/* SPDX-FileCopyrightText: 2009-2010 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2009-2012 Intel Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Adapted code from NVIDIA Corporation.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/volume_all.h`.

use render_math::*;

use crate::bvh::intersect_filter::bvh_volume_anyhit_triangle_filter;
use crate::bvh::nodes::*;
use crate::bvh::stack::TraversalStack;
use crate::bvh::types::*;
use crate::geom::motion_triangle_intersect::motion_triangle_intersect;
use crate::geom::object::*;
use crate::geom::triangle_intersect::triangle_intersect;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

/// Records hits with the surfaces of volumes, at most `isect_array.len()` and in no order. Returns their number.
#[inline(never)]
pub fn bvh_intersect_volume_all<const BVH_FUNCTION_FEATURES: u32>(
    kg: &KernelGlobals,
    ray: &Ray,
    isect_array: &mut [Intersection],
    visibility: u32,
) -> u32 {
    let max_hits = isect_array.len();
    if max_hits == 0 {
        return 0;
    }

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
    let isect_t = ray.tmax;

    /* The original also writes `isect_t` into the next free entry of the array, which nothing reads. */
    let mut num_hits = 0;

    /* traversal loop */
    loop {
        loop {
            /* traverse internal nodes */
            while node_addr >= 0 && node_addr != ENTRYPOINT_SENTINEL {
                let cnodes = kernel_data_fetch!(kg, bvh_nodes, node_addr);

                let (traverse_mask, dist) =
                    bvh_node_intersect(kg, P, dir, idir, tmin, isect_t, node_addr, visibility);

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
                    let prim_type = type_ & PRIMITIVE_ALL;
                    if prim_type == PRIMITIVE_TRIANGLE
                        || (prim_type == PRIMITIVE_MOTION_TRIANGLE && bvh_feature(BVH_FUNCTION_FEATURES, BVH_MOTION))
                    {
                        /* intersect ray against primitive */
                        for prim_addr in prim_addr..prim_addr2 {
                            debug_assert!(
                                (kernel_data_fetch!(kg, prim_type, prim_addr) as i32 & PRIMITIVE_ALL) == prim_type
                            );
                            /* only primitives from volume object */
                            let prim_object = if object == OBJECT_NONE {
                                kernel_data_fetch!(kg, prim_object, prim_addr) as i32
                            } else {
                                object
                            };
                            let prim = kernel_data_fetch!(kg, prim_index, prim_addr) as i32;
                            if bvh_volume_anyhit_triangle_filter::<false>(kg, prim_object, prim, &ray.self_, visibility)
                            {
                                continue;
                            }
                            let isect = &mut isect_array[num_hits];
                            let hit = if prim_type == PRIMITIVE_TRIANGLE {
                                triangle_intersect(
                                    kg, isect, P, dir, tmin, isect_t, visibility, prim_object, prim, prim_addr,
                                )
                            } else {
                                motion_triangle_intersect(
                                    kg, isect, P, dir, tmin, isect_t, ray.time, visibility, prim_object, prim,
                                    prim_addr,
                                )
                            };
                            if hit {
                                /* Move on to next entry in intersections array. */
                                num_hits += 1;
                                if num_hits == max_hits {
                                    return num_hits as u32;
                                }
                            }
                        }
                    }
                } else {
                    /* instance push */
                    object = kernel_data_fetch!(kg, prim_object, -prim_addr - 1) as i32;
                    let object_flag = kernel_data_fetch!(kg, object_flag, object);
                    if (object_flag & SD_OBJECT_HAS_VOLUME) != 0 {
                        if bvh_feature(BVH_FUNCTION_FEATURES, BVH_MOTION) {
                            bvh_instance_motion_push(kg, object, ray, &mut P, &mut dir, &mut idir);
                        } else {
                            bvh_instance_push(kg, object, ray, &mut P, &mut dir, &mut idir);
                        }

                        traversal_stack.push(ENTRYPOINT_SENTINEL);

                        node_addr = kernel_data_fetch!(kg, object_node, object) as i32;
                    } else {
                        /* pop */
                        object = OBJECT_NONE;
                        node_addr = traversal_stack.pop();
                    }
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

    num_hits as u32
}
