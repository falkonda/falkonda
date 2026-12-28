/* SPDX-FileCopyrightText: 2024-2025 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/radial_tiling.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::radial_tiling_shared::*;
use crate::svm::util::*;

/* The rounded polygon calculation functions are defined in radial_tiling_shared.rs. */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_radial_tiling(stack: &mut SVMStack, node: &SVMNodeRadialTiling) {
    let calculate_r_gon_parameter_field = stack_valid(node.segment_coordinates_offset);
    let calculate_segment_id = stack_valid(node.segment_id_offset);
    let calculate_max_unit_parameter = stack_valid(node.max_unit_parameter_offset);
    let calculate_x_axis_A_angle_bisector = stack_valid(node.x_axis_A_angle_bisector_offset);

    let coord: Float3 = stack_load(stack, node.vector);
    let r_gon_sides: f32 = stack_load(stack, node.r_gon_sides);
    let r_gon_roundness: f32 = stack_load(stack, node.r_gon_roundness);

    if calculate_r_gon_parameter_field || calculate_max_unit_parameter || calculate_x_axis_A_angle_bisector {
        let out_variables = calculate_out_variables(
            node.normalize_r_gon_parameter != 0,
            fmaxf(r_gon_sides, 2.0),
            clamp(r_gon_roundness, 0.0, 1.0),
            make_float2(coord.x, coord.y),
        );

        if calculate_r_gon_parameter_field {
            stack_store_float3(
                stack,
                node.segment_coordinates_offset,
                make_float3(out_variables.y, out_variables.x, 0.0),
            );
        }
        if calculate_max_unit_parameter {
            stack_store_float(stack, node.max_unit_parameter_offset, out_variables.z);
        }
        if calculate_x_axis_A_angle_bisector {
            stack_store_float(stack, node.x_axis_A_angle_bisector_offset, out_variables.w);
        }
    }

    if calculate_segment_id {
        stack_store_float(
            stack,
            node.segment_id_offset,
            calculate_out_segment_id(fmaxf(r_gon_sides, 2.0), make_float2(coord.x, coord.y)),
        );
    }
}
