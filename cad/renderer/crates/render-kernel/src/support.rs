/* SPDX-License-Identifier: Apache-2.0 */

//! What the port does not have. The host asks `unsupported` before it renders: a scene that needs one of these things
//! gets an error message, never a wrong picture.

use crate::features::*;
use crate::globals::KernelGlobals;
use crate::svm::svm::svm_unsupported;
use crate::types::*;
use crate::types_image::*;

/// The first reason why this kernel cannot render the scene, or `None` when it can.
pub fn unsupported(kg: &KernelGlobals) -> Option<&'static str> {
    let features = kg.data.kernel_features;
    let missing: [(u64, &str); 10] = [
        (KERNEL_FEATURE_HAIR, "hair curves"),
        (KERNEL_FEATURE_NODE_PRINCIPLED_HAIR, "the principled hair shader"),
        (KERNEL_FEATURE_POINTCLOUD, "point clouds"),
        (KERNEL_FEATURE_GSPLATS, "Gaussian splats"),
        (KERNEL_FEATURE_BAKING, "baking"),
        (KERNEL_FEATURE_PATH_GUIDING, "path guiding"),
        (KERNEL_FEATURE_OSL_SHADING, "Open Shading Language shaders"),
        (KERNEL_FEATURE_OSL_CAMERA, "cameras written in Open Shading Language"),
        (KERNEL_FEATURE_VOLUME, "volume shaders"),
        (KERNEL_FEATURE_MNEE, "caustics through shadows (manifold next event estimation)"),
    ];
    if let Some((_, what)) = missing.iter().find(|(bit, _)| features & bit != 0) {
        return Some(what);
    }
    if kg.data.bvh.bvh_layout != BVH_LAYOUT_BVH2 && !kg.objects.is_empty() {
        return Some("a scene tree other than BVH2");
    }
    if kg.image_textures.iter().any(|t| !tiles_in_memory(kg, t)) {
        return Some("images that are loaded in tiles while rendering");
    }
    if kg.image_info.iter().any(|i| is_nanovdb_type(i.data_type as i32)) {
        return Some("volume grids in NanoVDB format");
    }
    svm_unsupported(kg)
}

/// Whether all tiles of an image that is split into tiles are in memory (or could not be read, which has its own colour).
/// The kernel does not load any while it renders.
fn tiles_in_memory(kg: &KernelGlobals, tex: &KernelImageTexture) -> bool {
    if tex.tile_descriptor_offset == KERNEL_TILE_LOAD_NONE {
        return true;
    }
    /* First come the offsets of the levels, then the tiles of all levels. */
    let first = tex.tile_descriptor_offset as usize + tex.tile_levels as usize;
    kg.image_texture_tile_descriptors
        .get(first..first + tex.tile_num as usize)
        .is_some_and(|tiles| tiles.iter().all(|&t| kernel_tile_descriptor_loaded(t) || t == KERNEL_TILE_LOAD_FAILED))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_missing() {
        let mut kg = KernelGlobals::new();
        assert_eq!(unsupported(&kg), None);
        kg.data.kernel_features = KERNEL_FEATURE_SUBSURFACE | KERNEL_FEATURE_HAIR_THICK;
        assert_eq!(unsupported(&kg), Some("hair curves"));
        for (feature, what) in [(KERNEL_FEATURE_VOLUME, "volume shaders"), (KERNEL_FEATURE_MNEE, "caustics")] {
            kg.data.kernel_features = KERNEL_FEATURE_SUBSURFACE | feature;
            assert!(unsupported(&kg).is_some_and(|why| why.starts_with(what)), "{what}");
        }
        kg.data.kernel_features = KERNEL_FEATURE_SUBSURFACE;
        let objects = [KernelObject::default()];
        kg.objects = &objects;
        kg.data.bvh.bvh_layout = BVH_LAYOUT_EMBREE;
        assert_eq!(unsupported(&kg), Some("a scene tree other than BVH2"));
        kg.data.bvh.bvh_layout = BVH_LAYOUT_BVH2;
        assert_eq!(unsupported(&kg), None);
        let textures =
            [KernelImageTexture { tile_descriptor_offset: 1, tile_levels: 2, tile_num: 3, ..Default::default() }];
        kg.image_textures = &textures;
        assert_eq!(unsupported(&kg), Some("images that are loaded in tiles while rendering"));
        let loaded = kernel_tile_descriptor_encode(4, 5);
        let tiles = [9, 2, 4, loaded, KERNEL_TILE_LOAD_FAILED, KERNEL_TILE_LOAD_NONE];
        kg.image_texture_tile_descriptors = &tiles;
        assert_eq!(unsupported(&kg), Some("images that are loaded in tiles while rendering"));
        let tiles = [9, 2, 4, loaded, KERNEL_TILE_LOAD_FAILED, loaded];
        kg.image_texture_tile_descriptors = &tiles;
        assert_eq!(unsupported(&kg), None);
    }
}
