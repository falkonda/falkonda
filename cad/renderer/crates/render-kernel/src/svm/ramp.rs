/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/ramp.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::svm::node_types::*;
use crate::svm::util::*;

/* NOTE: svm_ramp.h, svm_ramp_util.h and node_ramp_util.h must stay consistent */

#[inline(always)]
pub fn fetch_float(kg: &KernelGlobals, offset: i32) -> f32 {
    __uint_as_float(kernel_data_fetch!(kg, svm_nodes, offset))
}

pub fn float_ramp_lookup(
    kg: &KernelGlobals,
    offset: i32,
    mut f: f32,
    interpolate: bool,
    extrapolate: bool,
    table_size: i32,
) -> f32 {
    if (f < 0.0 || f > 1.0) && extrapolate {
        let t0;
        let dy;
        if f < 0.0 {
            t0 = fetch_float(kg, offset);
            dy = t0 - fetch_float(kg, offset + 1);
            f = -f;
        } else {
            t0 = fetch_float(kg, offset + table_size - 1);
            dy = t0 - fetch_float(kg, offset + table_size - 2);
            f -= 1.0;
        }
        return t0 + dy * f * (table_size - 1) as f32;
    }

    f = saturatef(f) * (table_size - 1) as f32;

    /* clamp int as well in case of NaN */
    let i = clamp(float_to_int(f), 0, table_size - 1);
    let t = f - i as f32;

    let mut a = fetch_float(kg, offset + i);

    if interpolate && t > 0.0 {
        a = (1.0 - t) * a + t * fetch_float(kg, offset + i + 1);
    }

    a
}

pub fn rgb_ramp_lookup(
    kg: &KernelGlobals,
    offset: i32,
    mut f: f32,
    interpolate: bool,
    extrapolate: bool,
    table_size: i32,
) -> Float4 {
    if (f < 0.0 || f > 1.0) && extrapolate {
        let t0;
        let dy;
        if f < 0.0 {
            t0 = svm_node_get_data_float4(kg, offset);
            dy = t0 - svm_node_get_data_float4(kg, offset + 4);
            f = -f;
        } else {
            t0 = svm_node_get_data_float4(kg, offset + (table_size - 1) * 4);
            dy = t0 - svm_node_get_data_float4(kg, offset + (table_size - 2) * 4);
            f -= 1.0;
        }
        return t0 + dy * f * (table_size - 1) as f32;
    }

    f = saturatef(f) * (table_size - 1) as f32;

    /* clamp int as well in case of NaN */
    let i = clamp(float_to_int(f), 0, table_size - 1);
    let t = f - i as f32;

    let mut a = svm_node_get_data_float4(kg, offset + i * 4);

    if interpolate && t > 0.0 {
        a = (1.0 - t) * a + t * svm_node_get_data_float4(kg, offset + (i + 1) * 4);
    }

    a
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_rgb_ramp(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeRGBRamp, mut offset: i32) -> i32 {
    let fac: f32 = stack_load(stack, node.fac);
    let color = rgb_ramp_lookup(kg, offset, fac, node.interpolate != 0, false, node.table_size as i32);

    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, color.into());
    }
    if stack_valid(node.alpha_offset) {
        stack_store_float(stack, node.alpha_offset, color.w);
    }

    offset += node.table_size as i32 * 4;
    offset
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_curves(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeCurves, mut offset: i32) -> i32 {
    let fac: f32 = stack_load(stack, node.fac);
    let mut color: Float3 = stack_load(stack, node.color);

    let range_x = node.max_x - node.min_x;
    let relpos = (color - make_float3(node.min_x, node.min_x, node.min_x)) / range_x;

    let extrapolate = node.extrapolate != 0;
    let table_size = node.table_size as i32;
    let r = rgb_ramp_lookup(kg, offset, relpos.x, true, extrapolate, table_size).x;
    let g = rgb_ramp_lookup(kg, offset, relpos.y, true, extrapolate, table_size).y;
    let b = rgb_ramp_lookup(kg, offset, relpos.z, true, extrapolate, table_size).z;

    color = (1.0 - fac) * color + fac * make_float3(r, g, b);
    stack_store_float3(stack, node.out_offset, color);

    offset += table_size * 4;
    offset
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_curve(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeFloatCurve, mut offset: i32) -> i32 {
    let fac: f32 = stack_load(stack, node.fac);
    let mut in_: f32 = stack_load(stack, node.value_in);

    let range = node.max_x - node.min_x;
    let relpos = (in_ - node.min_x) / range;

    let table_size = node.table_size as i32;
    let v = float_ramp_lookup(kg, offset, relpos, true, node.extrapolate != 0, table_size);

    in_ = (1.0 - fac) * in_ + fac * v;
    stack_store_float(stack, node.out_offset, in_);

    offset += table_size;
    offset
}
