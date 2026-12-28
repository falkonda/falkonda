/* SPDX-FileCopyrightText: 2011-2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/util/image_2d.h`.
//!
//! Tiles are not loaded while rendering: all tiles of an image that is split into tiles must be in memory when the render
//! begins (`support::unsupported` looks after it). So nothing is written here, neither descriptors nor the access state
//! that tells the host which tiles it may drop.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::sample::lcg::*;
use crate::types::*;
use crate::types_image::*;

#[inline]
pub fn kernel_image_udim_map(kg: &KernelGlobals, id: i32, uv: &mut Float2) -> i32 {
    if id >= 0 {
        return id;
    }

    let tx = float_to_int(uv.x);
    let ty = float_to_int(uv.y);

    if tx < 0 || ty < 0 || tx >= 10 {
        return KERNEL_IMAGE_NONE;
    }

    let mut udim_id = -id - 1;
    let num_udims = kernel_data_fetch!(kg, image_texture_udims, udim_id).tile;
    udim_id += 1;
    let tile = 10i32.wrapping_mul(ty).wrapping_add(1001 + tx);

    for _ in 0..num_udims {
        let udim = kernel_data_fetch!(kg, image_texture_udims, udim_id);
        udim_id += 1;
        if udim.tile == tile {
            /* If we found the tile, offset the UVs to be relative to it. */
            uv.x -= tx as f32;
            uv.y -= ty as f32;
            return udim.image_texture_id;
        }
    }

    KERNEL_IMAGE_NONE
}

#[inline]
fn kernel_image_wrap(extension: ExtensionType, x: &mut f32) -> bool {
    match extension {
        EXTENSION_REPEAT => {
            *x -= floorf(*x);
            true
        }
        EXTENSION_CLIP => *x >= 0.0 && *x <= 1.0,
        EXTENSION_EXTEND => {
            *x = clamp(*x, 0.0, 1.0);
            true
        }
        EXTENSION_MIRROR => {
            let t = *x * 0.5;
            *x = 2.0 * (t - floorf(t));
            *x = if *x >= 1.0 { 2.0 - *x } else { *x };
            true
        }
        _ => false,
    }
}

#[inline]
pub fn kernel_image_tile_wrap(extension_s: ExtensionType, extension_t: ExtensionType, uv: &mut Float2) -> bool {
    let mut u = uv.x;
    let mut v = uv.y;
    let valid = kernel_image_wrap(extension_s, &mut u) && kernel_image_wrap(extension_t, &mut v);
    *uv = make_float2(u, v);
    valid
}

/* From UV coordinates in 0..1 range, compute tile and pixel coordinates. */
pub fn kernel_image_tile_map(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    tex: &KernelImageTexture,
    uv: Dual2,
    xy: &mut Float2,
) -> KernelTileDescriptor {
    /* Find mipmap level. Use squared lengths to avoid two sqrt operations,
     * compensating with 0.5 factor on the log2. Square as float to avoid
     * integer overflow. */
    let dudxy_sq = len_squared(make_float2(uv.dx.x, uv.dy.x)) * sqr(tex.width as f32);
    let dvdxy_sq = len_squared(make_float2(uv.dx.y, uv.dy.y)) * sqr(tex.height as f32);
    /* Limit max anisotropy ratio, to avoid loading too high mip resolutions
     * for stretched UV coordinates, which don't really benefit from it anyway. */
    let maxdxy_sq = max(dudxy_sq, dvdxy_sq);
    let mindxy_sq = min(dudxy_sq, dvdxy_sq);
    let inv_aniso_ratio_sq = 1.0 / (16.0 * 16.0);
    let mut flevel = 0.5 * fast_log2f(max(mindxy_sq, maxdxy_sq * inv_aniso_ratio_sq));

    /* Select mipmap level. */
    if sd.lcg_state != 0 {
        /* For rounding instead of flooring. */
        flevel += 0.5;

        /* Randomize mip level, except for some cases like displacement or importance map. */
        let transition = 0.5;
        flevel += (lcg_step_float(&mut sd.lcg_state) - 0.5) * transition;
    } else {
        /* When not using stochastic interpolation, round to higher level. */
    }

    flevel += kg.data.image.mip_bias;

    let level = clamp(float_to_int(flevel), 0, tex.tile_levels - 1);

    /* Compute width of this mipmap level. */
    let width = image_dimension_at_mip_level(tex.width, level);
    let height = image_dimension_at_mip_level(tex.height, level);

    /* Convert coordinates to pixel space.
     * Flip Y convention for tiles to match tx files. */
    *xy = make_float2(uv.val.x * width as f32, (1.0 - uv.val.y) * height as f32);

    /* Tile mapping */
    let ix = clamp(float_to_int(xy.x), 0, width - 1);
    let iy = clamp(float_to_int(xy.y), 0, height - 1);

    let tile_size_shift = tex.tile_size_shift;
    let tile_size_padded = (1 << tile_size_shift) + KERNEL_IMAGE_TEX_PADDING * 2;
    let tile_x = ix >> tile_size_shift;
    let tile_y = iy >> tile_size_shift;

    let tile_offset = kernel_data_fetch!(kg, image_texture_tile_descriptors, tex.tile_descriptor_offset + level as u32)
        as i32
        + tile_x
        + tile_y * divide_up_by_shift(width as usize, tile_size_shift as usize) as i32;

    let access_index = tex.tile_descriptor_offset + tile_offset as u32;
    let tile_descriptor = kernel_data_fetch!(kg, image_texture_tile_descriptors, access_index);

    if !kernel_tile_descriptor_loaded(tile_descriptor) {
        assert!(
            tile_descriptor == KERNEL_TILE_LOAD_FAILED,
            "a tile of an image is not in memory: support::unsupported() refuses this scene"
        );
        return tile_descriptor;
    }

    /* Remap coordinates into tiled image space. */
    let offset = kernel_tile_descriptor_offset(tile_descriptor) as i32;
    *xy += make_float2(
        (KERNEL_IMAGE_TEX_PADDING - (tile_x << tile_size_shift) + offset * tile_size_padded) as f32,
        (KERNEL_IMAGE_TEX_PADDING - (tile_y << tile_size_shift)) as f32,
    );

    tile_descriptor
}
