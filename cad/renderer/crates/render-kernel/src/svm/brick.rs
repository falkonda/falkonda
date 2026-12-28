/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/brick.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::util::*;

/* Brick */

/// fast integer noise
#[inline]
pub fn brick_noise(mut n: u32) -> f32 {
    n = n.wrapping_add(1013) & 0x7fffffff;
    n ^= n >> 13;
    let nn = n.wrapping_mul(n.wrapping_mul(n).wrapping_mul(60493).wrapping_add(19990303)).wrapping_add(1376312589)
        & 0x7fffffff;
    0.5 * (nn as f32 / 1073741824.0)
}

pub fn svm_brick(
    p: Float3,
    mortar_size: f32,
    mortar_smooth: f32,
    bias: f32,
    mut brick_width: f32,
    row_height: f32,
    offset_amount: f32,
    offset_frequency: i32,
    squash_amount: f32,
    squash_frequency: i32,
) -> Float2 {
    let mut offset = 0.0;

    let rownum = floor_to_int(p.y / row_height);

    if offset_frequency != 0 && squash_frequency != 0 {
        /* squash */
        brick_width *= if rownum % squash_frequency != 0 { 1.0 } else { squash_amount };
        /* offset */
        offset = if rownum % offset_frequency != 0 { 0.0 } else { brick_width * offset_amount };
    }

    let bricknum = floor_to_int((p.x + offset) / brick_width);

    let x = (p.x + offset) - brick_width * bricknum as f32;
    let y = p.y - row_height * rownum as f32;

    let tint = saturatef(brick_noise(as_uint(rownum.wrapping_shl(16).wrapping_add(bricknum & 0xFFFF))) + bias);
    let mut min_dist = min(min(x, y), min(brick_width - x, row_height - y));

    let mortar;
    if min_dist >= mortar_size {
        mortar = 0.0;
    } else if mortar_smooth == 0.0 {
        mortar = 1.0;
    } else {
        min_dist = 1.0 - min_dist / mortar_size;
        mortar = smoothstepf(min_dist / mortar_smooth);
    }

    make_float2(tint, mortar)
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_brick(stack: &mut SVMStack, node: &SVMNodeTexBrick) {
    let co = stack_load_float3(stack, node.co);
    let mut color1: Float3 = stack_load(stack, node.color1);
    let color2: Float3 = stack_load(stack, node.color2);
    let mortar: Float3 = stack_load(stack, node.mortar);
    let scale: f32 = stack_load(stack, node.scale);
    let mortar_size: f32 = stack_load(stack, node.mortar_size);
    let mortar_smooth: f32 = stack_load(stack, node.mortar_smooth);
    let bias: f32 = stack_load(stack, node.bias);
    let brick_width: f32 = stack_load(stack, node.brick_width);
    let row_height: f32 = stack_load(stack, node.row_height);

    let f2 = svm_brick(
        co * scale,
        mortar_size,
        mortar_smooth,
        bias,
        brick_width,
        row_height,
        node.offset_amount,
        node.offset_frequency as i32,
        node.squash_amount,
        node.squash_frequency as i32,
    );

    let tint = f2.x;
    let f = f2.y;

    if f != 1.0 {
        let facm = 1.0 - tint;
        color1 = facm * color1 + tint * color2;
    }

    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, color1 * (1.0 - f) + mortar * f);
    }
    if stack_valid(node.fac_offset) {
        stack_store_float(stack, node.fac_offset, f);
    }
}
