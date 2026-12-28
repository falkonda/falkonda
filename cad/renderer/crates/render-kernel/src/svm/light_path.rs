/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/light_path.h`.

use render_math::*;

use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;

/* Light Path Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_light_path<const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeLightPath,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) {
    let light_path = node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_LIGHT_PATH);
    let mut info = 0.0;

    match node.path_type {
        NODE_LP_camera => info = if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) != 0 { 1.0 } else { 0.0 },
        NODE_LP_shadow => info = if (path_visibility & PATH_RAY_VISIBILITY_SHADOW) != 0 { 1.0 } else { 0.0 },
        NODE_LP_diffuse => info = if (path_visibility & PATH_RAY_VISIBILITY_DIFFUSE) != 0 { 1.0 } else { 0.0 },
        NODE_LP_glossy => info = if (path_visibility & PATH_RAY_VISIBILITY_GLOSSY) != 0 { 1.0 } else { 0.0 },
        NODE_LP_singular => info = if (path_flag & PATH_RAY_SINGULAR) != 0 { 1.0 } else { 0.0 },
        NODE_LP_reflection => info = if (path_flag & PATH_RAY_REFLECT) != 0 { 1.0 } else { 0.0 },
        NODE_LP_transmission => info = if (path_visibility & PATH_RAY_VISIBILITY_TRANSMIT) != 0 { 1.0 } else { 0.0 },
        NODE_LP_volume_scatter => {
            info = if (path_visibility & PATH_RAY_VISIBILITY_VOLUME_SCATTER) != 0 { 1.0 } else { 0.0 }
        }
        NODE_LP_backfacing => info = if (sd.runtime_flag & SR_BACKFACING) != 0 { 1.0 } else { 0.0 },
        NODE_LP_ray_length => info = sd.ray_length,
        NODE_LP_ray_depth => {
            /* Read bounce from different locations depending on if this is a shadow
             * path. It's a bit dubious to have integrate state details leak into
             * this function but hard to avoid currently. */
            if light_path {
                info = state.integrator_state_bounce(path_flag) as f32;
            }

            /* For background, light emission and shadow evaluation from a
             * surface or volume we are effectively one bounce further. */
            if (path_visibility & PATH_RAY_VISIBILITY_SHADOW) != 0 || (path_flag & PATH_RAY_EMISSION) != 0 {
                info += 1.0;
            }
        }
        NODE_LP_ray_transparent => {
            if light_path {
                info = state.integrator_state_transparent_bounce(path_flag) as f32;
            }
        }
        NODE_LP_ray_diffuse => {
            if light_path {
                info = state.integrator_state_diffuse_bounce(path_flag) as f32;
            }
        }
        NODE_LP_ray_glossy => {
            if light_path {
                info = state.integrator_state_glossy_bounce(path_flag) as f32;
            }
        }
        NODE_LP_ray_transmission => {
            if light_path {
                info = state.integrator_state_transmission_bounce(path_flag) as f32;
            }
        }
        NODE_LP_ray_portal => {
            if light_path {
                info = state.integrator_state_portal_bounce(kg, path_flag) as f32;
            }
        }
        _ => {}
    }

    stack_store_float(stack, node.out_offset, info);
}

/* Light Falloff Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_light_falloff(sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeLightFalloff) {
    let mut strength: f32 = stack_load(stack, node.strength);

    if sd.ray_length == FLT_MAX {
        /* Distant lights (which have a ray_length of FLT_MAX) overflow when using most outputs of
         * the light falloff node. So just ignore the node in that case. */
        stack_store_float(stack, node.out_offset, strength);
        return;
    }

    match node.falloff_type {
        NODE_LIGHT_FALLOFF_QUADRATIC => {}
        NODE_LIGHT_FALLOFF_LINEAR => strength *= sd.ray_length,
        NODE_LIGHT_FALLOFF_CONSTANT => strength *= sd.ray_length * sd.ray_length,
        _ => {}
    }

    let smooth: f32 = stack_load(stack, node.smooth);

    if smooth > 0.0 {
        let squared = sd.ray_length * sd.ray_length;
        strength *= squared / (smooth + squared);
    }

    stack_store_float(stack, node.out_offset, strength);
}
