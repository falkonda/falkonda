/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/magic.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::util::*;

/* Magic */

pub fn svm_magic(p: Float3, scale: f32, n: i32, mut distortion: f32) -> Float3 {
    /*
     * Prevent NaNs due to input p
     * Sin and Cosine are periodic about [0 2*PI) so the following
     * will yield a more accurate result. As it stops the input values
     * going out of range for floats which caused a NaN. The
     * calculation of (px + py + pz)*5 can cause an Inf when one or more
     * values are very large the cos or sin of this results in a NaN
     * It also addresses the case where one dimension is large relative
     * to another which caused banding due to the loss of precision in the
     * smaller value. This is due to the value in the -2*PI to 2*PI range
     * effectively being lost due to floating point precision.
     */
    let px = fmodf(p.x * scale, M_2PI_F);
    let py = fmodf(p.y * scale, M_2PI_F);
    let pz = fmodf(p.z * scale, M_2PI_F);

    let mut x = sinf((px + py + pz) * 5.0);
    let mut y = cosf((-px + py - pz) * 5.0);
    let mut z = -cosf((-px - py + pz) * 5.0);

    if n > 0 {
        x *= distortion;
        y *= distortion;
        z *= distortion;
        y = -cosf(x - y + z);
        y *= distortion;

        if n > 1 {
            x = cosf(x - y - z);
            x *= distortion;

            if n > 2 {
                z = sinf(-x - y - z);
                z *= distortion;

                if n > 3 {
                    x = -cosf(-x + y - z);
                    x *= distortion;

                    if n > 4 {
                        y = -sinf(-x + y + z);
                        y *= distortion;

                        if n > 5 {
                            y = -cosf(-x + y + z);
                            y *= distortion;

                            if n > 6 {
                                x = cosf(x + y + z);
                                x *= distortion;

                                if n > 7 {
                                    z = sinf(x + y - z);
                                    z *= distortion;

                                    if n > 8 {
                                        x = -cosf(-x - y + z);
                                        x *= distortion;

                                        if n > 9 {
                                            y = -sinf(x - y + z);
                                            y *= distortion;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if distortion != 0.0 {
        distortion *= 2.0;
        x /= distortion;
        y /= distortion;
        z /= distortion;
    }

    make_float3(0.5 - x, 0.5 - y, 0.5 - z)
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_magic(stack: &mut SVMStack, node: &SVMNodeTexMagic) {
    let co = stack_load_float3(stack, node.co);
    let scale: f32 = stack_load(stack, node.scale);
    let distortion: f32 = stack_load(stack, node.distortion);

    let color = svm_magic(co, scale, node.depth as i32, distortion);

    if stack_valid(node.fac_offset) {
        stack_store_float(stack, node.fac_offset, average(color));
    }
    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, color);
    }
}
