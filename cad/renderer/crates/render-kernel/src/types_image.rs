/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_image.h`.

use render_math::*;

use crate::pod::Pod;

/* Color to use when images are not found. */

pub const IMAGE_MISSING_RGBA: Float4 = make_float4(1.0, 0.0, 1.0, 1.0);
pub const IMAGE_MISSING_RGB: Float3 = make_float3(1.0, 0.0, 1.0);

pub const KERNEL_IMAGE_NONE: i32 = i32::MAX;

/// Interpolation types for images.
pub type InterpolationType = i32;
pub const INTERPOLATION_NONE: InterpolationType = 255;
pub const INTERPOLATION_LINEAR: InterpolationType = 0;
pub const INTERPOLATION_CLOSEST: InterpolationType = 1;
pub const INTERPOLATION_CUBIC: InterpolationType = 2;
pub const INTERPOLATION_SMART: InterpolationType = 3;
pub const INTERPOLATION_NUM_TYPES: InterpolationType = 4;

/// Image data types supported by the kernel.
pub type ImageDataType = i32;
pub const IMAGE_DATA_TYPE_FLOAT4: ImageDataType = 0;
pub const IMAGE_DATA_TYPE_BYTE4: ImageDataType = 1;
pub const IMAGE_DATA_TYPE_HALF4: ImageDataType = 2;
pub const IMAGE_DATA_TYPE_FLOAT: ImageDataType = 3;
pub const IMAGE_DATA_TYPE_BYTE: ImageDataType = 4;
pub const IMAGE_DATA_TYPE_HALF: ImageDataType = 5;
pub const IMAGE_DATA_TYPE_USHORT4: ImageDataType = 6;
pub const IMAGE_DATA_TYPE_USHORT: ImageDataType = 7;
pub const IMAGE_DATA_TYPE_NANOVDB_FLOAT: ImageDataType = 8;
pub const IMAGE_DATA_TYPE_NANOVDB_FLOAT3: ImageDataType = 9;
pub const IMAGE_DATA_TYPE_NANOVDB_FLOAT4: ImageDataType = 10;
pub const IMAGE_DATA_TYPE_NANOVDB_FPN: ImageDataType = 11;
pub const IMAGE_DATA_TYPE_NANOVDB_FP16: ImageDataType = 12;
pub const IMAGE_DATA_TYPE_NANOVDB_EMPTY: ImageDataType = 13;
pub const IMAGE_DATA_NUM_TYPES: ImageDataType = 14;

#[inline]
pub const fn is_nanovdb_type(type_: i32) -> bool {
    type_ >= IMAGE_DATA_TYPE_NANOVDB_FLOAT && type_ <= IMAGE_DATA_TYPE_NANOVDB_EMPTY
}

#[inline]
pub const fn image_data_type_channels(type_: ImageDataType) -> i32 {
    match type_ {
        IMAGE_DATA_TYPE_FLOAT4
        | IMAGE_DATA_TYPE_BYTE4
        | IMAGE_DATA_TYPE_HALF4
        | IMAGE_DATA_TYPE_USHORT4
        | IMAGE_DATA_TYPE_NANOVDB_FLOAT4 => 4,
        IMAGE_DATA_TYPE_NANOVDB_FLOAT3 => 3,
        IMAGE_DATA_TYPE_FLOAT
        | IMAGE_DATA_TYPE_BYTE
        | IMAGE_DATA_TYPE_HALF
        | IMAGE_DATA_TYPE_USHORT
        | IMAGE_DATA_TYPE_NANOVDB_FLOAT
        | IMAGE_DATA_TYPE_NANOVDB_FPN
        | IMAGE_DATA_TYPE_NANOVDB_FP16 => 1,
        IMAGE_DATA_TYPE_NANOVDB_EMPTY => 0,
        _ => 4,
    }
}

#[inline(always)]
pub fn image_dimension_at_mip_level(size: i32, miplevel: i32) -> i32 {
    /* Shift to divide by power 2^miplevel. For the case where the other dimension
     * is large, clamp so this dimension stays at 1 while the other keeps halving. */
    max(1, size >> miplevel)
}

/// Alpha types
/// How to treat alpha in images.
pub type ImageAlphaType = i32;
pub const IMAGE_ALPHA_UNASSOCIATED: ImageAlphaType = 0;
pub const IMAGE_ALPHA_ASSOCIATED: ImageAlphaType = 1;
pub const IMAGE_ALPHA_CHANNEL_PACKED: ImageAlphaType = 2;
pub const IMAGE_ALPHA_IGNORE: ImageAlphaType = 3;
pub const IMAGE_ALPHA_AUTO: ImageAlphaType = 4;
pub const IMAGE_ALPHA_NUM_TYPES: ImageAlphaType = 5;

/// Image format types
pub type ImageFormatType = i32;
pub const IMAGE_FORMAT_PLAIN: ImageFormatType = 0;
pub const IMAGE_FORMAT_EQUIANGULAR: ImageFormatType = 1;

/// Extension types for images.
///
/// Defines how the image is extrapolated past its original bounds.
pub type ExtensionType = i32;
/// Cause the image to repeat horizontally and vertically.
pub const EXTENSION_REPEAT: ExtensionType = 0;
/// Extend by repeating edge pixels of the image.
pub const EXTENSION_EXTEND: ExtensionType = 1;
/// Clip to image size and set exterior pixels as transparent.
pub const EXTENSION_CLIP: ExtensionType = 2;
/// Repeatedly flip the image horizontally and vertically.
pub const EXTENSION_MIRROR: ExtensionType = 3;
pub const EXTENSION_NUM_TYPES: ExtensionType = 4;

pod_struct! {
    no_default;
    /// Kernel data structure describing device image objects.
    pub struct KernelImageInfo {
        /// Pointer, offset or image/texture object depending on device.
        pub data: u64,
        /// Data Type
        pub data_type: u8,
        /// Interpolation and extension type, `extension_s` is for the horizontal axis
        /// and `extension_t` for the vertical axis.
        pub interpolation: u8,
        pub extension_s: u8,
        pub extension_t: u8,
        /// Dimensions.
        pub width: u32,
        pub height: u32,
        pub inv_width: f32,
        pub inv_height: f32,
        pub _pad: u32,
    }
}

impl Default for KernelImageInfo {
    fn default() -> Self {
        KernelImageInfo {
            data: 0,
            data_type: IMAGE_DATA_NUM_TYPES as u8,
            interpolation: INTERPOLATION_NONE as u8,
            extension_s: EXTENSION_REPEAT as u8,
            extension_t: EXTENSION_REPEAT as u8,
            width: 0,
            height: 0,
            inv_width: 0.0,
            inv_height: 0.0,
            _pad: 0,
        }
    }
}

pod_struct! {
    /// KernelImageTexture index for UDIM tile.
    pub struct KernelImageUDIM {
        pub tile: i32,
        pub image_texture_id: i32,
    }
}

/* Tile descriptor load status. Values lower than these mean the tile has been
 * successfully loaded, and the value encodes where the tile is stored. */

/// Tile is not in memory.
pub const KERNEL_TILE_LOAD_NONE: u32 = 0xFFFFFFFF;
/// Tile loading failed, will not try again.
pub const KERNEL_TILE_LOAD_FAILED: u32 = KERNEL_TILE_LOAD_NONE - 1;
/// A host thread is loading this tile.
pub const KERNEL_TILE_LOAD_IN_PROGRESS: u32 = KERNEL_TILE_LOAD_NONE - 2;

/* Tile access state, written by the kernel and read back by the host. */

/// Tile has not been accessed since the last clear.
pub const KERNEL_TILE_ACCESS_NONE: u8 = 0;
/// Kernel hit a cache miss on this tile, it needs to be loaded.
pub const KERNEL_TILE_ACCESS_REQUESTED: u8 = 1 << 0;
/// Tile was accessed since the last clear.
pub const KERNEL_TILE_ACCESS_USED: u8 = 1 << 1;

pod_struct! {
    no_default;
    /// Kernel data structure for image textures.
    ///
    /// This describes a logical image texture for the shading system, that may be stored
    /// in one or more device image objects described by KernelImageInfo. This is to
    /// support on demand loading of tiles.
    pub struct KernelImageTexture {
        /// Index into image object map.
        pub image_info_id: u32,
        /// Tile descriptor offset and count in image_texture_tile_descriptors.
        pub tile_descriptor_offset: u32,
        pub tile_size_shift: i32,
        pub tile_levels: i32,
        pub tile_num: i32,
        /// Image dimensions
        pub width: i32,
        pub height: i32,
        /// Interpolation and extension type, `extension_s` is for the horizontal axis
        /// and `extension_t` for the vertical axis.
        pub interpolation: u8,
        pub extension_s: u8,
        pub extension_t: u8,
        /// Transform for 3D textures.
        pub use_transform_3d: u8,
        /// Number of channels, also available when only some tiles are loaded.
        pub channels: u8,
        pub _pad: [u8; 15],
        pub transform_3d: Transform,
        /// Fallback or fixed color.
        pub average_color: Float4,
    }
}

impl Default for KernelImageTexture {
    fn default() -> Self {
        KernelImageTexture {
            image_info_id: KERNEL_IMAGE_NONE as u32,
            tile_descriptor_offset: KERNEL_TILE_LOAD_NONE,
            tile_size_shift: 0,
            tile_levels: 0,
            tile_num: 0,
            width: 0,
            height: 0,
            interpolation: INTERPOLATION_NONE as u8,
            extension_s: EXTENSION_REPEAT as u8,
            extension_t: EXTENSION_REPEAT as u8,
            use_transform_3d: 0,
            channels: 0,
            _pad: [0; 15],
            transform_3d: Transform::zeroed(),
            average_color: Float4::zeroed(),
        }
    }
}

pub const KERNEL_IMAGE_TEX_PADDING: i32 = 2;

pub type KernelTileDescriptor = u32;

#[inline]
pub const fn kernel_tile_descriptor_encode(image_info_id: u32, offset: u32) -> KernelTileDescriptor {
    image_info_id | (offset << 24)
}

#[inline]
pub const fn kernel_tile_descriptor_image_info_id(tile: KernelTileDescriptor) -> u32 {
    tile & 0xffffff
}

#[inline]
pub const fn kernel_tile_descriptor_offset(tile: KernelTileDescriptor) -> u32 {
    tile >> 24
}

#[inline]
pub const fn kernel_tile_descriptor_loaded(tile: KernelTileDescriptor) -> bool {
    tile < KERNEL_TILE_LOAD_IN_PROGRESS
}
