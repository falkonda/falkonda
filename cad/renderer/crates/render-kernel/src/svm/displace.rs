/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/displace.h`.

use render_math::*;

use crate::features::*;
use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::geom::primitive::*;
use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::differential::*;

/* Bump Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_set_bump<const NODE_FEATURE_MASK: u64>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeSetBump,
) {
    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_BUMP) {
        /* get normal input */
        let mut normal_in = stack_load_float3_default(stack, node.normal_offset, sd.N);

        /* If we have saved bump state, read the full differential from there.
         * Just using the compact form in those cases leads to incorrect normals (see #111588). */
        let mut dP = if node.bump_state_offset == SVM_STACK_INVALID {
            differential_from_compact(sd.Ng, sd.dP)
        } else {
            differential3 {
                dx: stack_load_float3(stack, node.bump_state_offset as u32 + 4),
                dy: stack_load_float3(stack, node.bump_state_offset as u32 + 7),
            }
        };

        if node.use_object_space != 0 {
            object_inverse_normal_transform(kg, sd, &mut normal_in);
            object_inverse_dir_transform(kg, sd, &mut dP.dx);
            object_inverse_dir_transform(kg, sd, &mut dP.dy);
        }

        /* get surface tangents from normal */
        let Rx = cross(dP.dy, normal_in);
        let Ry = cross(normal_in, dP.dx);

        /* get bump values */
        let h_c = stack_load_float(stack, node.center_offset);
        let h_x = stack_load_float(stack, node.dx_offset);
        let h_y = stack_load_float(stack, node.dy_offset);

        /* compute surface gradient and determinant */
        let det = dot(dP.dx, Rx);
        let surfgrad = (h_x - h_c) * Rx + (h_y - h_c) * Ry;

        let absdet = fabsf(det);

        let mut strength: f32 = stack_load(stack, node.strength);
        let mut scale: f32 = stack_load(stack, node.scale);

        if node.invert != 0 {
            scale *= -1.0;
        }

        strength = max(strength, 0.0);

        /* Compute and output perturbed normal.
         * dP'dx = dPdx + scale * (h_x - h_c) / filter_width * normal
         * dP'dy = dPdy + scale * (h_y - h_c) / filter_width * normal
         * N' = cross(dP'dx, dP'dy)
         *    = cross(dPdx, dPdy) - scale * ((h_y - h_c) / filter_width * Ry + (h_x - h_c) /
         * filter_width * Rx) ≈ det * normal_in - scale * surfgrad / filter_width
         */
        let mut normal_out =
            safe_normalize(node.bump_filter_width * absdet * normal_in - scale * signf(det) * surfgrad);
        if is_zero(normal_out) {
            normal_out = normal_in;
        } else {
            normal_out = normalize(strength * normal_out + (1.0 - strength) * normal_in);
        }

        if node.use_object_space != 0 {
            object_normal_transform(kg, sd, &mut normal_out);
        }

        stack_store_float3(stack, node.out_offset, normal_out);
    } else {
        stack_store_float3(stack, node.out_offset, zero_float3());
    }
}

/* Displacement Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_set_displacement<const NODE_FEATURE_MASK: u64>(
    sd: &mut ShaderData,
    stack: &SVMStack,
    node: &SVMNodeSetDisplacement,
) {
    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_BUMP) {
        let dP = stack_load_float3(stack, node.fac_offset);
        sd.P += dP;
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_displacement<const NODE_FEATURE_MASK: u64>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeDisplacement,
) {
    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_BUMP) {
        let height: f32 = stack_load(stack, node.height);
        let midlevel: f32 = stack_load(stack, node.midlevel);
        let scale: f32 = stack_load(stack, node.scale);
        let normal = stack_load_float3_default(stack, node.normal_offset, sd.N);

        let mut dP = normal;

        if node.space == NODE_NORMAL_MAP_OBJECT {
            /* Object space. */
            object_inverse_normal_transform(kg, sd, &mut dP);
            dP *= (height - midlevel) * scale;
            object_dir_transform(kg, sd, &mut dP);
        } else {
            /* World space. */
            dP *= (height - midlevel) * scale;
        }

        stack_store_float3(stack, node.out_offset, dP);
    } else {
        stack_store_float3(stack, node.out_offset, zero_float3());
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_vector_displacement<const NODE_FEATURE_MASK: u64>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeVectorDisplacement,
) {
    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_BUMP) {
        let vector: Float3 = stack_load(stack, node.vector);
        let midlevel: f32 = stack_load(stack, node.midlevel);
        let scale: f32 = stack_load(stack, node.scale);
        let mut dP = (vector - make_float3(midlevel, midlevel, midlevel)) * scale;

        if node.space == NODE_NORMAL_MAP_TANGENT {
            /* Tangent space. */
            let mut normal = sd.N;
            object_inverse_normal_transform(kg, sd, &mut normal);

            let attr = find_attribute(kg, sd, node.attr as u64);
            let tangent: Float3 =
                if is_attribute_found(&attr) { primitive_surface_attribute(kg, sd, attr) } else { normalize(sd.dPdu) };

            let mut bitangent = safe_normalize(cross(normal, tangent));
            let attr_sign = find_attribute(kg, sd, node.attr_sign as u64);
            if is_attribute_found(&attr_sign) {
                let sign: f32 = primitive_surface_attribute(kg, sd, attr_sign);
                bitangent *= sign;
            }

            dP = tangent * dP.x + normal * dP.y + bitangent * dP.z;
        }

        if node.space != NODE_NORMAL_MAP_WORLD {
            /* Tangent or object space. */
            object_dir_transform(kg, sd, &mut dP);
        }

        stack_store_float3(stack, node.displacement_offset, dP);
    } else {
        stack_store_float3(stack, node.displacement_offset, zero_float3());
    }
}
