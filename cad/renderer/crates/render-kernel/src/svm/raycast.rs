/* SPDX-FileCopyrightText: 2011-2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/raycast.h`.

use render_math::*;

use crate::bvh::bvh::*;
use crate::features::*;
use crate::geom::shader_data::*;
use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;
use crate::kernel_data_fetch;
use crate::svm::attribute::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::differential::*;

#[allow(clippy::too_many_arguments)]
fn svm_raycast(
    kg: &KernelGlobals,
    sd: &ShaderData,
    position: Float3,
    direction: Float3,
    distance: f32,
    only_local: bool,
    bump_filter_width: f32,
    hit_sd: &mut ShaderData,
) -> bool {
    /* Early out if no sampling needed. */
    if distance <= 0.0 || sd.object == OBJECT_NONE {
        return false;
    }

    /* Can't ray-trace from shaders like displacement, before BVH exists. */
    if kg.data.bvh.bvh_layout == BVH_LAYOUT_NONE {
        return false;
    }

    let mut tmin = 0.0;
    let mut avoid_self_intersection = false;
    if bump_filter_width > 0.0 {
        /* If evaluating for bump mapping at a shifted position, increase min distance by slightly more
         * than the shift distance to avoid self intersections. */
        tmin = bump_filter_width * sd.dP * 1.1;
    } else {
        avoid_self_intersection = isequal(position, sd.P);
    }

    /* Create ray. */
    let ray = Ray {
        P: position,
        D: direction,
        tmin,
        tmax: distance,
        time: sd.time,
        self_: RaySelfPrimitives {
            object: if avoid_self_intersection { sd.object } else { OBJECT_NONE },
            prim: if avoid_self_intersection { sd.prim } else { PRIM_NONE },
            light_object: OBJECT_NONE,
            light_prim: PRIM_NONE,
        },
        dP: differential_zero_compact(),
        dD: differential_zero_compact(),
        ..Default::default()
    };

    let mut isect = Intersection::default();
    if only_local {
        let mut local_isect = LocalIntersection::default();
        scene_intersect_local::<false>(kg, &ray, &mut local_isect, sd.object, None, 1);
        if local_isect.num_hits == 0 {
            return false;
        }
        isect = local_isect.hits[0];
    } else if !scene_intersect(kg, &ray, PATH_RAY_VISIBILITY_RAYCAST, &mut isect) {
        return false;
    }

    shader_setup_from_ray(kg, hit_sd, &ray, &isect);
    true
}

fn svm_raycast_attr_eval_and_store(
    kg: &KernelGlobals,
    stack: &mut SVMStack,
    attribute_node: &SVMNodeAttr,
    hit_sd: &ShaderData,
) {
    let type_ = attribute_node.output_type;
    let desc = svm_node_attr_init(kg, hit_sd, attribute_node);
    let data: Float3 = svm_node_attr_surface_eval(kg, hit_sd, stack, attribute_node, type_, desc);
    svm_node_attr_store(type_, stack, attribute_node.out_offset as u32, data);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_raycast<const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    _state: &State,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeRaycast,
    mut offset: i32,
) -> i32 {
    let distance: f32 = stack_load(stack, node.distance);

    let mut is_hit = 0.0;
    let mut is_self_hit = 0.0;
    let mut hit_distance = distance;
    let mut hit_position = make_float3_f(0.0);
    let mut hit_normal = make_float3_f(0.0);

    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_RAYTRACE) {
        let position: Float3 = stack_load(stack, node.position);
        let direction: Float3 = stack_load(stack, node.direction);

        let mut hit_sd = ShaderData::default();

        if svm_raycast(kg, sd, position, direction, distance, node.only_local != 0, node.bump_filter_width, &mut hit_sd)
        {
            is_hit = 1.0;
            is_self_hit = if sd.object == hit_sd.object { 1.0 } else { 0.0 };
            hit_distance = hit_sd.ray_length;
            hit_position = position + direction * hit_distance;
            hit_normal = hit_sd.N;

            for _ in 0..node.num_attributes {
                let node_type = kernel_data_fetch!(kg, svm_nodes, offset);
                offset += 1;
                debug_assert!(node_type == NODE_ATTR as u32);
                let attribute_node: &SVMNodeAttr = svm_node_get(kg, &mut offset);
                svm_raycast_attr_eval_and_store(kg, stack, attribute_node, &hit_sd);
            }
        }
    }

    if is_hit == 0.0 {
        for _ in 0..node.num_attributes {
            let node_type = kernel_data_fetch!(kg, svm_nodes, offset);
            offset += 1;
            debug_assert!(node_type == NODE_ATTR as u32);
            let attribute_node: &SVMNodeAttr = svm_node_get(kg, &mut offset);
            svm_node_attr_store(attribute_node.output_type, stack, attribute_node.out_offset as u32, zero_float3());
        }
    }

    if stack_valid(node.is_hit_offset) {
        stack_store_float(stack, node.is_hit_offset, is_hit);
    }
    if stack_valid(node.is_self_hit_offset) {
        stack_store_float(stack, node.is_self_hit_offset, is_self_hit);
    }
    if stack_valid(node.hit_distance_offset) {
        stack_store_float(stack, node.hit_distance_offset, hit_distance);
    }
    if stack_valid(node.hit_position_offset) {
        stack_store_float3(stack, node.hit_position_offset, hit_position);
    }
    if stack_valid(node.hit_normal_offset) {
        stack_store_float3(stack, node.hit_normal_offset, hit_normal);
    }

    offset
}
