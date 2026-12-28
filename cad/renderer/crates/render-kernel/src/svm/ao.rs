/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/ao.h`.

use render_math::*;

use crate::bvh::bvh::*;
use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::state::*;
use crate::integrator::state_util::IntegratorGenericState;
use crate::sample::mapping::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::util::differential::*;

fn svm_ao(
    kg: &KernelGlobals,
    state: &IntegratorState,
    sd: &ShaderData,
    mut N: Float3,
    mut max_dist: f32,
    num_samples: i32,
    flags: u32,
) -> f32 {
    if (flags & NODE_AO_GLOBAL_RADIUS as u32) != 0 {
        max_dist = kg.data.integrator.ao_bounces_distance;
    }

    /* Early out if no sampling needed. */
    if max_dist <= 0.0 || num_samples < 1 || sd.object == OBJECT_NONE {
        return 1.0;
    }

    /* Can't ray-trace from shaders like displacement, before BVH exists. */
    if kg.data.bvh.bvh_layout == BVH_LAYOUT_NONE {
        return 1.0;
    }

    if (flags & NODE_AO_INSIDE as u32) != 0 {
        N = -N;
    }

    let mut T = zero_float3();
    let mut B = zero_float3();
    make_orthonormals(N, &mut T, &mut B);

    /* TODO: support ray-tracing in shadow shader evaluation? */
    let mut rng_state = RNGState::default();
    path_state_rng_load(state, &mut rng_state);

    let mut unoccluded = 0;
    for sample in 0..num_samples {
        let rand_disk = path_branched_rng_2D(kg, &rng_state, sample, num_samples, PRNG_SURFACE_AO);

        let d = sample_uniform_disk(rand_disk);
        let D = make_float3(d.x, d.y, safe_sqrtf(1.0 - dot(d, d)));

        /* Create ray. */
        let ray = Ray {
            P: sd.P,
            D: to_global(D, T, B, N),
            tmin: 0.0,
            tmax: max_dist,
            time: sd.time,
            self_: RaySelfPrimitives {
                object: sd.object,
                prim: sd.prim,
                light_object: OBJECT_NONE,
                light_prim: PRIM_NONE,
            },
            dP: differential_zero_compact(),
            dD: differential_zero_compact(),
            ..Default::default()
        };

        if (flags & NODE_AO_ONLY_LOCAL as u32) != 0 {
            if !scene_intersect_local::<false>(kg, &ray, &mut LocalIntersection::default(), sd.object, None, 0) {
                unoccluded += 1;
            }
        } else if !scene_intersect_shadow(kg, &ray, PATH_RAY_VISIBILITY_SHADOW_OPAQUE) {
            unoccluded += 1;
        }
    }

    unoccluded as f32 / num_samples as f32
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_ao<const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeAmbientOcclusion,
) {
    let mut ao = 1.0;

    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_RAYTRACE) {
        let state = state.as_path().expect("only shaders on a path trace rays");
        let dist: f32 = stack_load(stack, node.dist);
        let mut normal = stack_load_float3_default(stack, node.normal_offset, sd.N);
        normal = safe_normalize(normal);

        ao = svm_ao(kg, state, sd, normal, dist, node.samples as i32, node.flags as u32);
    }

    if stack_valid(node.out_ao_offset) {
        stack_store_float(stack, node.out_ao_offset, ao);
    }

    if stack_valid(node.out_color_offset) {
        let color: Float3 = stack_load(stack, node.color);
        stack_store_float3(stack, node.out_color_offset, ao * color);
    }
}
