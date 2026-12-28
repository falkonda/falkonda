/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/data_arrays.h`.
//!
//! One list for everybody who has to do something with every array of the scene: `kernel_data_arrays! { callback }`
//! becomes `callback! { Type name; Type name; ... }`.

use crate::pod_struct;

pod_struct! {
    /// `util/types_spherical_harmonics.h`: only Gaussian splats have them, and those are refused (`support.rs`). The type is
    /// here because the scene has an array of it.
    pub struct PackedSphericalHarmonicsRest {
        pub coefficients: [u8; 45],
    }
}

/// The scene arrays, in the order of the original.
///
/// `image_texture_tile_descriptors` and `image_texture_tile_access_state` are written by the original's kernel when it
/// loads parts of images on demand. The port has no such cache (see `support.rs`), so nothing writes them here.
#[macro_export]
macro_rules! kernel_data_arrays {
    ($callback:ident) => {
        $callback! {
            /* BVH2, not used for OptiX or Embree. */
            Float4 bvh_nodes;
            Float4 bvh_leaf_nodes;
            u32 prim_type;
            u32 prim_visibility;
            u32 prim_index;
            u32 prim_object;
            u32 object_node;
            Float2 prim_time;

            /* objects */
            KernelObject objects;
            Transform object_motion_pass;
            DecomposedTransform object_motion;
            u32 object_flag;
            u32 object_prim_offset;

            /* cameras */
            DecomposedTransform camera_motion;

            /* triangles */
            u32 tri_shader;
            Uint3 tri_vindex;
            PackedFloat3 tri_verts;

            /* curves */
            KernelCurve curves;
            Float4 curve_keys;
            KernelCurveSegment curve_segments;

            /* pointclouds */
            Float4 points;
            u32 points_shader;

            /* attributes */
            AttributeMap attributes_map;
            f32 attributes_float;
            Float2 attributes_float2;
            PackedFloat3 attributes_float3;
            Float4 attributes_float4;
            Uchar4 attributes_uchar4;
            PackedNormal attributes_normal;
            Quaternion attributes_quaternion;
            PackedSphericalHarmonicsRest attributes_spherical_harmonics_rest;

            /* lights */
            KernelLightDistribution light_distribution;
            KernelLight lights;
            Float2 light_background_marginal_cdf;
            Float2 light_background_conditional_cdf;

            /* light tree */
            KernelLightTreeNode light_tree_nodes;
            KernelLightTreeEmitter light_tree_emitters;
            u32 light_to_tree;
            u32 object_lookup_offset;
            u32 triangle_to_tree;

            /* particles */
            KernelParticle particles;

            /* shaders */
            u32 svm_nodes;
            KernelShader shaders;

            /* lookup tables */
            f32 lookup_table;

            /* tabulated Sobol sample pattern */
            f32 sample_pattern_lut;

            /* ies lights */
            f32 ies;

            /* volume */
            KernelOctreeNode volume_tree_nodes;
            KernelOctreeRoot volume_tree_roots;
            i32 volume_tree_root_ids;
            f32 volume_step_size;

            /* image textures */
            KernelImageTexture image_textures;
            KernelTileDescriptor image_texture_tile_descriptors;
            u8 image_texture_tile_access_state;
            KernelImageUDIM image_texture_udims;
            KernelImageInfo image_info;
        }
    };
}
