/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/types.h`.

/// 64 object BVH + 64 mesh BVH + 64 object node splitting
pub const ENTRYPOINT_SENTINEL: i32 = 0x76543210;
pub const BVH_STACK_SIZE: usize = 192;

/* BVH intersection function variations */
pub const BVH_MOTION: u32 = 1;
pub const BVH_HAIR: u32 = 2;
pub const BVH_POINTCLOUD: u32 = 4;

/// `BVH_FEATURE(f)`: the original compiles each traversal several times with other `BVH_FUNCTION_FEATURES`; here they
/// are a constant parameter of the function.
#[inline(always)]
pub const fn bvh_feature(bvh_function_features: u32, f: u32) -> bool {
    (bvh_function_features & f) != 0
}
