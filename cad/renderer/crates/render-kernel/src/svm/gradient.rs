/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/gradient.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Gradient */

pub fn svm_gradient(p: Float3, type_: NodeGradientType) -> f32 {
    let x = p.x;
    let y = p.y;
    let z = p.z;

    if type_ == NODE_BLEND_LINEAR {
        return x;
    }
    if type_ == NODE_BLEND_QUADRATIC {
        let r = fmaxf(x, 0.0);
        return r * r;
    }
    if type_ == NODE_BLEND_EASING {
        let r = fminf(fmaxf(x, 0.0), 1.0);
        let t = r * r;

        return 3.0 * t - 2.0 * t * r;
    }
    if type_ == NODE_BLEND_DIAGONAL {
        return (x + y) * 0.5;
    }
    if type_ == NODE_BLEND_RADIAL {
        return atan2f(y, x) / M_2PI_F + 0.5;
    }

    /* Bias a little bit for the case where p is a unit length vector,
     * to get exactly zero instead of a small random value depending
     * on float precision. */
    let r = fmaxf(0.999999 - sqrtf(x * x + y * y + z * z), 0.0);

    if type_ == NODE_BLEND_QUADRATIC_SPHERE {
        return r * r;
    }
    if type_ == NODE_BLEND_SPHERICAL {
        return r;
    }

    0.0
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_gradient(stack: &mut SVMStack, node: &SVMNodeTexGradient) {
    let co = stack_load_float3(stack, node.co);

    let mut f = svm_gradient(co, node.gradient_type);
    f = saturatef(f);

    if stack_valid(node.fac_offset) {
        stack_store_float(stack, node.fac_offset, f);
    }
    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, make_float3(f, f, f));
    }
}
