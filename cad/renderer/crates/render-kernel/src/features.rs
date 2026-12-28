/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/features.h`.
//!
//! The original can be built without some of its features (`__VOLUME__` and so on). The port is always the build with
//! all of them; the ones it does not have are refused by the host before a render.

/// Shader nodes.
pub const KERNEL_FEATURE_NODE_BSDF: u64 = 1 << 0;
pub const KERNEL_FEATURE_NODE_EMISSION: u64 = 1 << 1;
pub const KERNEL_FEATURE_NODE_VOLUME: u64 = 1 << 2;
pub const KERNEL_FEATURE_NODE_BUMP: u64 = 1 << 3;
pub const KERNEL_FEATURE_NODE_BUMP_STATE: u64 = 1 << 4;
pub const KERNEL_FEATURE_NODE_VORONOI_EXTRA: u64 = 1 << 5;
pub const KERNEL_FEATURE_NODE_RAYTRACE: u64 = 1 << 6;
pub const KERNEL_FEATURE_NODE_AOV: u64 = 1 << 7;
pub const KERNEL_FEATURE_NODE_LIGHT_PATH: u64 = 1 << 8;
pub const KERNEL_FEATURE_NODE_PRINCIPLED_HAIR: u64 = 1 << 9;
pub const KERNEL_FEATURE_NODE_PORTAL: u64 = 1 << 10;

/// Use path tracing kernels.
pub const KERNEL_FEATURE_PATH_TRACING: u64 = 1 << 11;

/// BVH/sampling kernel features.
pub const KERNEL_FEATURE_POINTCLOUD: u64 = 1 << 12;
pub const KERNEL_FEATURE_HAIR_RIBBON: u64 = 1 << 13;
pub const KERNEL_FEATURE_HAIR_THICK: u64 = 1 << 14;
pub const KERNEL_FEATURE_HAIR: u64 = KERNEL_FEATURE_HAIR_RIBBON | KERNEL_FEATURE_HAIR_THICK;
pub const KERNEL_FEATURE_OBJECT_MOTION: u64 = 1 << 15;

/// Denotes whether baking functionality is needed.
pub const KERNEL_FEATURE_BAKING: u64 = 1 << 16;

/// Use subsurface scattering materials.
pub const KERNEL_FEATURE_SUBSURFACE: u64 = 1 << 17;

/// Use volume materials.
pub const KERNEL_FEATURE_VOLUME: u64 = 1 << 18;

/// Use Transparent shadows
pub const KERNEL_FEATURE_TRANSPARENT: u64 = 1 << 19;

/// Use shadow catcher.
pub const KERNEL_FEATURE_SHADOW_CATCHER: u64 = 1 << 20;

/// Light render passes.
pub const KERNEL_FEATURE_LIGHT_PASSES: u64 = 1 << 21;

/// AO.
pub const KERNEL_FEATURE_AO_PASS: u64 = 1 << 22;
pub const KERNEL_FEATURE_AO_ADDITIVE: u64 = 1 << 23;
pub const KERNEL_FEATURE_AO: u64 = KERNEL_FEATURE_AO_PASS | KERNEL_FEATURE_AO_ADDITIVE;

/// MNEE.
pub const KERNEL_FEATURE_MNEE: u64 = 1 << 24;

/// Path guiding.
pub const KERNEL_FEATURE_PATH_GUIDING: u64 = 1 << 25;

/// OSL.
pub const KERNEL_FEATURE_OSL_SHADING: u64 = 1 << 26;
pub const KERNEL_FEATURE_OSL_CAMERA: u64 = 1 << 27;

/// Light and shadow linking.
pub const KERNEL_FEATURE_LIGHT_LINKING: u64 = 1 << 28;
pub const KERNEL_FEATURE_SHADOW_LINKING: u64 = 1 << 29;

/// Use denoising kernels and output denoising passes.
pub const KERNEL_FEATURE_DENOISING: u64 = 1 << 30;

/// Light tree.
pub const KERNEL_FEATURE_LIGHT_TREE: u64 = 1 << 31;

/// Gaussian splats.
pub const KERNEL_FEATURE_GSPLATS: u64 = 1 << 32;

/* Shader node feature mask, to specialize shader evaluation for kernels. */

pub const KERNEL_FEATURE_NODE_MASK_SURFACE_LIGHT: u64 = KERNEL_FEATURE_NODE_EMISSION
    | KERNEL_FEATURE_NODE_VORONOI_EXTRA
    | KERNEL_FEATURE_NODE_LIGHT_PATH
    | KERNEL_FEATURE_NODE_PORTAL;
pub const KERNEL_FEATURE_NODE_MASK_SURFACE_BACKGROUND: u64 =
    KERNEL_FEATURE_NODE_MASK_SURFACE_LIGHT | KERNEL_FEATURE_NODE_AOV;
pub const KERNEL_FEATURE_NODE_MASK_SURFACE_SHADOW: u64 = KERNEL_FEATURE_NODE_BSDF
    | KERNEL_FEATURE_NODE_EMISSION
    | KERNEL_FEATURE_NODE_BUMP
    | KERNEL_FEATURE_NODE_BUMP_STATE
    | KERNEL_FEATURE_NODE_VORONOI_EXTRA
    | KERNEL_FEATURE_NODE_LIGHT_PATH
    | KERNEL_FEATURE_NODE_PRINCIPLED_HAIR
    | KERNEL_FEATURE_NODE_PORTAL;
pub const KERNEL_FEATURE_NODE_MASK_SURFACE: u64 = KERNEL_FEATURE_NODE_MASK_SURFACE_SHADOW
    | KERNEL_FEATURE_NODE_RAYTRACE
    | KERNEL_FEATURE_NODE_AOV
    | KERNEL_FEATURE_NODE_LIGHT_PATH;
pub const KERNEL_FEATURE_NODE_MASK_VOLUME: u64 = KERNEL_FEATURE_NODE_EMISSION
    | KERNEL_FEATURE_NODE_VOLUME
    | KERNEL_FEATURE_NODE_VORONOI_EXTRA
    | KERNEL_FEATURE_NODE_LIGHT_PATH
    | KERNEL_FEATURE_NODE_PORTAL;
pub const KERNEL_FEATURE_NODE_MASK_DISPLACEMENT: u64 = KERNEL_FEATURE_NODE_VORONOI_EXTRA
    | KERNEL_FEATURE_NODE_BUMP
    | KERNEL_FEATURE_NODE_BUMP_STATE
    | KERNEL_FEATURE_NODE_PORTAL;
pub const KERNEL_FEATURE_NODE_MASK_BUMP: u64 = KERNEL_FEATURE_NODE_MASK_DISPLACEMENT;

/// `IF_KERNEL_NODES_FEATURE(BUMP)` is `if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_BUMP)`. With a constant
/// mask the compiler drops the part that is not needed.
#[inline(always)]
pub const fn node_feature(node_feature_mask: u64, feature: u64) -> bool {
    node_feature_mask & feature != 0
}
