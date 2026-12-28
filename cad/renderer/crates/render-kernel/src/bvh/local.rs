/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2009-2012 Intel Corporation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted from code by Intel & NVIDIA.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/local.h`.
//!
//! This is a template BVH traversal function for finding local intersections around the shading point, for subsurface
//! scattering and bevel. We disable various features for performance, and for instanced objects avoid traversing other
//! parts of the scene.

use render_math::*;

use crate::bvh::nodes::*;
use crate::bvh::stack::TraversalStack;
use crate::bvh::types::*;
use crate::bvh::util::*;
use crate::geom::motion_triangle_intersect::motion_triangle_intersect_local;
use crate::geom::object::*;
use crate::geom::triangle_intersect::triangle_intersect_local;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

#[inline(never)]
pub fn bvh_intersect_local<const BVH_FUNCTION_FEATURES: u32>(
    kg: &KernelGlobals,
    ray: &Ray,
    local_isect: &mut LocalIntersection,
    local_object: i32,
    mut lcg_state: Option<&mut u32>,
    max_hits: i32,
) -> bool {
    /* traversal stack; the deepest entry says that the traversal is at its end */
    let mut traversal_stack = TraversalStack::new();

    /* traversal variables in registers */
    let mut node_addr = kernel_data_fetch!(kg, object_node, local_object) as i32;

    /* ray parameters in registers */
    let mut P = ray.P;
    let mut dir = bvh_clamp_direction(ray.D);
    let mut idir = bvh_inverse_direction(dir);
    let tmin = ray.tmin;
    let mut object = OBJECT_NONE;
    let isect_t = ray.tmax;

    local_isect.num_hits = 0;

    let object_flag = kernel_data_fetch!(kg, object_flag, local_object);
    if (object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
        if bvh_feature(BVH_FUNCTION_FEATURES, BVH_MOTION) {
            bvh_instance_motion_push(kg, local_object, ray, &mut P, &mut dir, &mut idir);
        } else {
            bvh_instance_push(kg, local_object, ray, &mut P, &mut dir, &mut idir);
        }
        object = local_object;
    }

    /* traversal loop */
    loop {
        /* traverse internal nodes */
        while node_addr >= 0 && node_addr != ENTRYPOINT_SENTINEL {
            let cnodes = kernel_data_fetch!(kg, bvh_nodes, node_addr);

            let (traverse_mask, dist) =
                bvh_node_intersect(kg, P, dir, idir, tmin, isect_t, node_addr, PATH_RAY_VISIBILITY_OBJECT_ALL);

            node_addr = __float_as_int(cnodes.z);
            let mut node_addr_child1 = __float_as_int(cnodes.w);

            if traverse_mask == 3 {
                /* Both children were intersected, push the farther one. */
                let is_closest_child1 = dist[1] < dist[0];
                if is_closest_child1 {
                    core::mem::swap(&mut node_addr, &mut node_addr_child1);
                }

                traversal_stack.push(node_addr_child1);
            } else {
                /* One child was intersected. */
                if traverse_mask == 2 {
                    node_addr = node_addr_child1;
                } else if traverse_mask == 0 {
                    /* Neither child was intersected. */
                    node_addr = traversal_stack.pop();
                }
            }
        }

        /* if node is leaf, fetch triangle list */
        if node_addr < 0 {
            let leaf = kernel_data_fetch!(kg, bvh_leaf_nodes, -node_addr - 1);
            let prim_addr = __float_as_int(leaf.x);

            let prim_addr2 = __float_as_int(leaf.y);
            let type_ = __float_as_int(leaf.w);

            /* pop */
            node_addr = traversal_stack.pop();

            /* primitive intersection */
            let prim_type = type_ & PRIMITIVE_ALL;
            if prim_type == PRIMITIVE_TRIANGLE
                || (prim_type == PRIMITIVE_MOTION_TRIANGLE && bvh_feature(BVH_FUNCTION_FEATURES, BVH_MOTION))
            {
                /* intersect ray against primitive */
                for prim_addr in prim_addr..prim_addr2 {
                    debug_assert!(
                        (kernel_data_fetch!(kg, prim_type, prim_addr) as i32 & PRIMITIVE_ALL) == prim_type
                    );

                    /* Only intersect with matching object, for instanced objects we
                     * already know we are only intersecting the right object. */
                    if object == OBJECT_NONE && kernel_data_fetch!(kg, prim_object, prim_addr) as i32 != local_object {
                        continue;
                    }

                    /* Skip self intersection. */
                    let prim = kernel_data_fetch!(kg, prim_index, prim_addr) as i32;
                    if intersection_skip_self_local(&ray.self_, prim) {
                        continue;
                    }

                    let lcg_state = lcg_state.as_deref_mut();
                    let stop = if prim_type == PRIMITIVE_TRIANGLE {
                        triangle_intersect_local(
                            kg, local_isect, P, dir, local_object, prim, tmin, isect_t, lcg_state, max_hits,
                        )
                    } else {
                        motion_triangle_intersect_local(
                            kg, local_isect, P, dir, ray.time, local_object, prim, tmin, isect_t, lcg_state, max_hits,
                        )
                    };
                    if stop {
                        return true;
                    }
                }
            }
        }
        if node_addr == ENTRYPOINT_SENTINEL {
            break;
        }
    }

    false
}
