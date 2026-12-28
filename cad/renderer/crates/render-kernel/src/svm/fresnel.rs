/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/fresnel.h`.

use render_math::*;

use crate::closure::bsdf_util::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;

/* Fresnel Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_fresnel(sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeFresnel) {
    let mut eta: f32 = stack_load(stack, node.ior);
    let normal_in = stack_load_float3_default(stack, node.normal_offset, sd.N);

    eta = fmaxf(eta, 1e-5);
    eta = if (sd.runtime_flag & SR_BACKFACING) != 0 { 1.0 / eta } else { eta };

    let f = fresnel_dielectric_cos(dot(sd.wi, normal_in), eta);

    stack_store_float(stack, node.out_offset, f);
}

/* Layer Weight Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_layer_weight(sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeLayerWeight) {
    let mut blend: f32 = stack_load(stack, node.blend);
    let normal_in = stack_load_float3_default(stack, node.normal_offset, sd.N);

    let mut f;

    if node.weight_type == NODE_LAYER_WEIGHT_FRESNEL {
        let mut eta = fmaxf(1.0 - blend, 1e-5);
        eta = if (sd.runtime_flag & SR_BACKFACING) != 0 { eta } else { 1.0 / eta };
        f = fresnel_dielectric_cos(dot(sd.wi, normal_in), eta);
    } else {
        f = fabsf(dot(sd.wi, normal_in));

        if blend != 0.5 {
            blend = clamp(blend, 0.0, 1.0f32 - 1e-5f32);
            blend = if blend < 0.5 { 2.0 * blend } else { 0.5 / (1.0 - blend) };

            f = powf(f, blend);
        }

        f = 1.0 - f;
    }

    stack_store_float(stack, node.out_offset, f);
}
