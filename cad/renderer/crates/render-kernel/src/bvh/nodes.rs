/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/nodes.h`.
//!
//! `dist` of the original comes back together with the mask of the children that were hit.

use render_math::*;

use crate::geom::object::bvh_inverse_direction;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

#[inline(always)]
pub fn bvh_unaligned_node_fetch_space(kg: &KernelGlobals, node_addr: i32, child: i32) -> Transform {
    let child_addr = node_addr + child * 3;
    Transform {
        x: kernel_data_fetch!(kg, bvh_nodes, child_addr + 1),
        y: kernel_data_fetch!(kg, bvh_nodes, child_addr + 2),
        z: kernel_data_fetch!(kg, bvh_nodes, child_addr + 3),
    }
}

#[inline(always)]
pub fn bvh_aligned_node_intersect(
    kg: &KernelGlobals,
    P: Float3,
    idir: Float3,
    tmin: f32,
    tmax: f32,
    node_addr: i32,
    visibility: u32,
) -> (i32, [f32; 2]) {
    /* fetch node data */
    let node_addr = node_addr as usize;
    let &[cnodes, node0, node1, node2] = &kg.bvh_nodes[node_addr..node_addr + 4] else { unreachable!() };

    /* Intersect ray against child nodes, both at once: x and y of each vector belong to child 0 and 1. The same formulas in the
     * same order as in the original, which has them one by one; see `lanes.rs` of render-math. */
    let slab = |node: Float4, P: f32, idir: f32| {
        let lohi = F32x4::from(node).sub(F32x4::splat(P)).mul(F32x4::splat(idir));
        (lohi.min(lohi.zwzw()), lohi.max(lohi.zwzw()))
    };
    let (minx, maxx) = slab(node0, P.x, idir.x);
    let (miny, maxy) = slab(node1, P.y, idir.y);
    let (minz, maxz) = slab(node2, P.z, idir.z);
    /* As max4 and min4. */
    let cmin = F32x4::splat(tmin).max(minx).max(miny.max(minz));
    let cmax = F32x4::splat(tmax).min(maxx).min(maxy.min(maxz));

    /* this visibility test gives a 5% performance hit, how to solve? */
    let visible = ((__float_as_uint(cnodes.x) & visibility) != 0) as i32
        | (((__float_as_uint(cnodes.y) & visibility) != 0) as i32) << 1;
    (cmax.ge(cmin) & visible, [cmin.x(), cmin.y()])
}

#[inline(always)]
pub fn bvh_unaligned_node_intersect_child(
    kg: &KernelGlobals,
    P: Float3,
    dir: Float3,
    tmin: f32,
    tmax: f32,
    node_addr: i32,
    child: i32,
    dist: &mut f32,
) -> bool {
    let space = bvh_unaligned_node_fetch_space(kg, node_addr, child);
    let aligned_dir = transform_direction(&space, dir);
    let aligned_P = transform_point(&space, P);
    let nrdir = -bvh_inverse_direction(aligned_dir);
    let lower_xyz = aligned_P * nrdir;
    let upper_xyz = lower_xyz - nrdir;
    let near_x = min(lower_xyz.x, upper_xyz.x);
    let near_y = min(lower_xyz.y, upper_xyz.y);
    let near_z = min(lower_xyz.z, upper_xyz.z);
    let far_x = max(lower_xyz.x, upper_xyz.x);
    let far_y = max(lower_xyz.y, upper_xyz.y);
    let far_z = max(lower_xyz.z, upper_xyz.z);
    let tnear = max4(tmin, near_x, near_y, near_z);
    let tfar = min4(tmax, far_x, far_y, far_z);
    *dist = tnear;
    tnear <= tfar
}

#[inline(always)]
pub fn bvh_unaligned_node_intersect(
    kg: &KernelGlobals,
    P: Float3,
    dir: Float3,
    tmin: f32,
    tmax: f32,
    node_addr: i32,
    visibility: u32,
) -> (i32, [f32; 2]) {
    let mut mask = 0;
    let mut dist = [0.0; 2];
    let cnodes = kernel_data_fetch!(kg, bvh_nodes, node_addr);
    if bvh_unaligned_node_intersect_child(kg, P, dir, tmin, tmax, node_addr, 0, &mut dist[0])
        && (__float_as_uint(cnodes.x) & visibility) != 0
    {
        mask |= 1;
    }
    if bvh_unaligned_node_intersect_child(kg, P, dir, tmin, tmax, node_addr, 1, &mut dist[1])
        && (__float_as_uint(cnodes.y) & visibility) != 0
    {
        mask |= 2;
    }
    (mask, dist)
}

#[inline(always)]
pub fn bvh_node_intersect(
    kg: &KernelGlobals,
    P: Float3,
    dir: Float3,
    idir: Float3,
    tmin: f32,
    tmax: f32,
    node_addr: i32,
    visibility: u32,
) -> (i32, [f32; 2]) {
    let node = kernel_data_fetch!(kg, bvh_nodes, node_addr);
    if (__float_as_uint(node.x) & PATH_RAY_VISIBILITY_NODE_UNALIGNED) != 0 {
        return bvh_unaligned_node_intersect(kg, P, dir, tmin, tmax, node_addr, visibility);
    }
    bvh_aligned_node_intersect(kg, P, idir, tmin, tmax, node_addr, visibility)
}
