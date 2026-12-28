/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2009-2012 Intel Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/traversal.h`.
//!
//! The original includes the file once for each set of features. Here they are the constant `BVH_FUNCTION_FEATURES`.
//! Curves (`BVH_HAIR`) and points are left out, so all nodes are aligned.

use render_math::*;

use crate::bvh::nodes::*;
use crate::bvh::stack::TraversalStack;
use crate::bvh::types::*;
use crate::bvh::util::*;
use crate::geom::motion_triangle_intersect::motion_triangle_intersect;
use crate::geom::object::*;
use crate::geom::triangle_intersect::triangle_intersect;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

/// Finds the closest hit.
#[inline(never)]
pub fn bvh_intersect<const BVH_FUNCTION_FEATURES: u32>(
    kg: &KernelGlobals,
    ray: &Ray,
    isect: &mut Intersection,
    visibility: u32,
) -> bool {
    /* traversal stack; the deepest entry says that the traversal is at its end */
    let mut traversal_stack = TraversalStack::new();

    /* traversal variables in registers */
    let mut node_addr = kg.data.bvh.root;

    /* ray parameters in registers */
    let mut P = ray.P;
    let mut dir = bvh_clamp_direction(ray.D);
    let mut idir = bvh_inverse_direction(dir);
    let tmin = ray.tmin;
    let mut object = OBJECT_NONE;

    isect.t = ray.tmax;
    isect.u = 0.0;
    isect.v = 0.0;
    isect.prim = PRIM_NONE;
    isect.object = OBJECT_NONE;

    /* traversal loop */
    loop {
        loop {
            /* traverse internal nodes */
            while node_addr >= 0 && node_addr != ENTRYPOINT_SENTINEL {
                let cnodes = kernel_data_fetch!(kg, bvh_nodes, node_addr);

                let (traverse_mask, dist) =
                    bvh_aligned_node_intersect(kg, P, idir, tmin, isect.t, node_addr, visibility);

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

                if prim_addr >= 0 {
                    let prim_addr2 = __float_as_int(leaf.y);
                    let type_ = __float_as_int(leaf.w);

                    /* pop */
                    node_addr = traversal_stack.pop();

                    /* primitive intersection */
                    for prim_addr in prim_addr..prim_addr2 {
                        let prim_object = if object == OBJECT_NONE {
                            kernel_data_fetch!(kg, prim_object, prim_addr) as i32
                        } else {
                            object
                        };
                        let prim = kernel_data_fetch!(kg, prim_index, prim_addr) as i32;
                        if intersection_skip_self_shadow(&ray.self_, prim_object, prim) {
                            continue;
                        }

                        if intersection_skip_shadow_link(kg, &ray.self_, prim_object) {
                            continue;
                        }

                        let tmax = isect.t;
                        let hit = match type_ & PRIMITIVE_ALL {
                            PRIMITIVE_TRIANGLE => triangle_intersect(
                                kg, isect, P, dir, tmin, tmax, visibility, prim_object, prim, prim_addr,
                            ),
                            PRIMITIVE_MOTION_TRIANGLE if bvh_feature(BVH_FUNCTION_FEATURES, BVH_MOTION) => {
                                motion_triangle_intersect(
                                    kg, isect, P, dir, tmin, tmax, ray.time, visibility, prim_object, prim, prim_addr,
                                )
                            }
                            _ => false,
                        };
                        /* shadow ray early termination */
                        if hit && (visibility & PATH_RAY_VISIBILITY_SHADOW_OPAQUE) != 0 {
                            return true;
                        }
                    }
                } else {
                    /* instance push */
                    object = kernel_data_fetch!(kg, prim_object, -prim_addr - 1) as i32;

                    if bvh_feature(BVH_FUNCTION_FEATURES, BVH_MOTION) {
                        bvh_instance_motion_push(kg, object, ray, &mut P, &mut dir, &mut idir);
                    } else {
                        bvh_instance_push(kg, object, ray, &mut P, &mut dir, &mut idir);
                    }

                    traversal_stack.push(ENTRYPOINT_SENTINEL);

                    node_addr = kernel_data_fetch!(kg, object_node, object) as i32;
                }
            }
            if node_addr == ENTRYPOINT_SENTINEL {
                break;
            }
        }

        if !traversal_stack.is_empty() {
            debug_assert!(object != OBJECT_NONE);

            /* instance pop */
            bvh_instance_pop(ray, &mut P, &mut dir, &mut idir);

            object = OBJECT_NONE;
            node_addr = traversal_stack.pop();
        }
        if node_addr == ENTRYPOINT_SENTINEL {
            break;
        }
    }

    isect.prim != PRIM_NONE
}
