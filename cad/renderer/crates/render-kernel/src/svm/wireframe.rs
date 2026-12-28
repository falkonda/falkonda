/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/wireframe.h`.

use render_math::*;

use crate::geom::motion_triangle::*;
use crate::geom::object::*;
use crate::geom::triangle::*;
use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::differential::*;

/* Wireframe Node */

pub fn wireframe(
    kg: &KernelGlobals,
    sd: &ShaderData,
    dP: differential3,
    size: f32,
    pixel_size: i32,
    P: &Float3,
) -> f32 {
    if sd.prim != PRIM_NONE && (sd.type_ & PRIMITIVE_TRIANGLE) != 0 {
        let mut Co = [zero_float3(); 3];
        let mut pixelwidth = 1.0;

        /* Triangles */
        let np = 3;

        if (sd.type_ & PRIMITIVE_MOTION) != 0 {
            motion_triangle_vertices(kg, sd.object, sd.prim, sd.time, &mut Co);
        } else {
            triangle_vertices(kg, sd.object, sd.prim, &mut Co);
        }

        if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
            object_position_transform(kg, sd, &mut Co[0]);
            object_position_transform(kg, sd, &mut Co[1]);
            object_position_transform(kg, sd, &mut Co[2]);
        }

        if pixel_size != 0 {
            // Project the derivatives of P to the viewing plane defined
            // by I so we have a measure of how big is a pixel at this point
            let pixelwidth_x = len(dP.dx - dot(dP.dx, sd.wi) * sd.wi);
            let pixelwidth_y = len(dP.dy - dot(dP.dy, sd.wi) * sd.wi);
            // Take the average of both axis' length
            pixelwidth = (pixelwidth_x + pixelwidth_y) * 0.5;
        }

        // Use half the width as the neighbor face will render the
        // other half. And take the square for fast comparison
        pixelwidth *= 0.5 * size;
        pixelwidth *= pixelwidth;
        for i in 0..np {
            let i2 = if i != 0 { i - 1 } else { np - 1 };
            let dir = *P - Co[i];
            let edge = Co[i] - Co[i2];
            let crs = cross(edge, dir);
            // At this point dot(crs, crs) / dot(edge, edge) is
            // the square of area / length(edge) == square of the
            // distance to the edge.
            if dot(crs, crs) < (dot(edge, edge) * pixelwidth) {
                return 1.0;
            }
        }
    }
    0.0
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_wireframe(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeWireframe) {
    /* Input Data */
    let size: f32 = stack_load(stack, node.in_size);
    let pixel_size = node.use_pixel_size as i32;

    /* Calculate wireframe */
    let dP = differential_from_compact(sd.Ng, sd.dP);
    let mut P = sd.P;

    if node.bump_offset == NODE_BUMP_OFFSET_DX {
        P += dP.dx * node.bump_filter_width;
    } else if node.bump_offset == NODE_BUMP_OFFSET_DY {
        P += dP.dy * node.bump_filter_width;
    }

    let f = wireframe(kg, sd, dP, size, pixel_size, &P);

    if stack_valid(node.out_fac_offset) {
        stack_store_float(stack, node.out_fac_offset, f);
    }
}
