/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/map_range.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Map Range Node */

pub fn smootherstep(edge0: f32, edge1: f32, mut x: f32) -> f32 {
    x = clamp(safe_divide(x - edge0, edge1 - edge0), 0.0, 1.0);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_map_range(stack: &mut SVMStack, node: &SVMNodeMapRange) {
    let value: f32 = stack_load(stack, node.value);
    let from_min: f32 = stack_load(stack, node.from_min);
    let from_max: f32 = stack_load(stack, node.from_max);
    let to_min: f32 = stack_load(stack, node.to_min);
    let to_max: f32 = stack_load(stack, node.to_max);
    let steps: f32 = stack_load(stack, node.steps);

    let result;

    if from_max != from_min {
        let mut factor = value;
        match node.range_type {
            NODE_MAP_RANGE_STEPPED => {
                factor = (value - from_min) / (from_max - from_min);
                factor = if steps > 0.0 { floorf(factor * (steps + 1.0)) / steps } else { 0.0 };
            }
            NODE_MAP_RANGE_SMOOTHSTEP => {
                factor = if from_min > from_max {
                    1.0 - smoothstep(from_max, from_min, factor)
                } else {
                    smoothstep(from_min, from_max, factor)
                };
            }
            NODE_MAP_RANGE_SMOOTHERSTEP => {
                factor = if from_min > from_max {
                    1.0 - smootherstep(from_max, from_min, factor)
                } else {
                    smootherstep(from_min, from_max, factor)
                };
            }
            /* NODE_MAP_RANGE_LINEAR */
            _ => {
                factor = (value - from_min) / (from_max - from_min);
            }
        }
        result = to_min + factor * (to_max - to_min);
    } else {
        result = 0.0;
    }
    stack_store_float(stack, node.result_offset, result);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_vector_map_range(stack: &mut SVMStack, node: &SVMNodeVectorMapRange) {
    let value: Float3 = stack_load(stack, node.value);
    let from_min: Float3 = stack_load(stack, node.from_min);
    let from_max: Float3 = stack_load(stack, node.from_max);
    let to_min: Float3 = stack_load(stack, node.to_min);
    let to_max: Float3 = stack_load(stack, node.to_max);
    let steps: Float3 = stack_load(stack, node.steps);

    let use_clamp = if node.range_type == NODE_MAP_RANGE_SMOOTHSTEP || node.range_type == NODE_MAP_RANGE_SMOOTHERSTEP {
        0
    } else {
        node.use_clamp as i32
    };
    let mut factor = safe_divide(value - from_min, from_max - from_min);
    match node.range_type {
        NODE_MAP_RANGE_STEPPED => {
            factor = make_float3(
                if steps.x > 0.0 { floorf(factor.x * (steps.x + 1.0)) / steps.x } else { 0.0 },
                if steps.y > 0.0 { floorf(factor.y * (steps.y + 1.0)) / steps.y } else { 0.0 },
                if steps.z > 0.0 { floorf(factor.z * (steps.z + 1.0)) / steps.z } else { 0.0 },
            );
        }
        NODE_MAP_RANGE_SMOOTHSTEP => {
            factor = clamp(factor, zero_float3(), one_float3());
            factor = (make_float3(3.0, 3.0, 3.0) - 2.0 * factor) * (factor * factor);
        }
        NODE_MAP_RANGE_SMOOTHERSTEP => {
            factor = clamp(factor, zero_float3(), one_float3());
            factor = factor * factor * factor * (factor * (factor * 6.0 - 15.0) + 10.0);
        }
        /* NODE_MAP_RANGE_LINEAR */
        _ => {}
    }
    let mut result = to_min + factor * (to_max - to_min);
    if use_clamp > 0 {
        result.x =
            if to_min.x > to_max.x { clamp(result.x, to_max.x, to_min.x) } else { clamp(result.x, to_min.x, to_max.x) };
        result.y =
            if to_min.y > to_max.y { clamp(result.y, to_max.y, to_min.y) } else { clamp(result.y, to_min.y, to_max.y) };
        result.z =
            if to_min.z > to_max.z { clamp(result.z, to_max.z, to_min.z) } else { clamp(result.z, to_min.z, to_max.z) };
    }

    stack_store_float3(stack, node.result_offset, result);
}
