/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/util/image.h`.
//!
//! The pixels of image `image_info_id` are `kg.images[image_info_id]`, as bytes that begin at a multiple of 16. Views of
//! them as `Float4`, `Uchar4` and so on come from `pod::cast_slice`.

use core::ops::{Add, Mul};

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::pod::{Pod, cast_slice};
use crate::types::*;
use crate::types_image::*;
use crate::util::image_2d::*;

#[inline(always)]
fn set_cubic_spline_weights(t: f32) -> [f32; 4] {
    [
        (((-1.0 / 6.0) * t + 0.5) * t - 0.5) * t + (1.0 / 6.0),
        ((0.5 * t - 1.0) * t) * t + (2.0 / 3.0),
        ((-0.5 * t + 0.5) * t + 0.5) * t + (1.0 / 6.0),
        (1.0 / 6.0) * t * t * t,
    ]
}

/// The type of a pixel as it lies in memory (`TexT`) and what it is read as (`OutT`, `f32` or `Float4`).
/// Numbers of 16 bits are read as half or as whole numbers, so half has a type of its own here.
trait Texel {
    type TexT: Pod;
    type OutT: Copy + MakeZero + Add<Output = Self::OutT> + Mul<f32, Output = Self::OutT>;
    fn read(r: Self::TexT) -> Self::OutT;
}

macro_rules! texel {
    ($($name:ident: $TexT:ty => $OutT:ty, |$r:ident| $read:expr;)+) => {$(
        struct $name;
        impl Texel for $name {
            type TexT = $TexT;
            type OutT = $OutT;
            #[inline(always)]
            fn read($r: $TexT) -> $OutT {
                $read
            }
        }
    )+};
}

texel! {
    TexelFloat4: Float4 => Float4, |r| r;
    TexelByte4: Uchar4 => Float4, |r| {
        let f = 1.0 / 255.0;
        make_float4(r.x as f32 * f, r.y as f32 * f, r.z as f32 * f, r.w as f32 * f)
    };
    TexelByte: u8 => f32, |r| r as f32 * (1.0 / 255.0);
    TexelFloat: f32 => f32, |r| r;
    TexelHalf4: Ushort4 => Float4, |r| {
        half4_to_float4_image(Half4 { x: Half(r.x), y: Half(r.y), z: Half(r.z), w: Half(r.w) })
    };
    TexelHalf: u16 => f32, |r| half_to_float_image(Half(r));
    TexelUshort: u16 => f32, |r| r as f32 * (1.0 / 65535.0);
    TexelUshort4: Ushort4 => Float4, |r| {
        let f = 1.0 / 65535.0;
        make_float4(r.x as f32 * f, r.y as f32 * f, r.z as f32 * f, r.w as f32 * f)
    };
}

/* Read 2D Texture Data
 * Does not check if data request is in bounds. */
#[inline(always)]
fn read<T: Texel>(data: &[T::TexT], x: i32, y: i32, width: i32) -> T::OutT {
    T::read(data[(y as i64 * width as i64 + x as i64) as usize])
}

/* Read 2D Texture Data Clip
 * Returns transparent black if data request is out of bounds. */
#[inline(always)]
fn read_clip<T: Texel>(data: &[T::TexT], x: i32, y: i32, width: i32, height: i32) -> T::OutT {
    if x < 0 || x >= width || y < 0 || y >= height {
        return make_zero();
    }
    T::read(data[(y as i64 * width as i64 + x as i64) as usize])
}

/// The whole part and the rest. A number that does not fit an `i32` wraps around, as it does in the compiled original.
#[inline(always)]
fn frac(x: f32) -> (f32, i32) {
    let i = float_to_int(x).wrapping_sub(if x < 0.0 { 1 } else { 0 });
    (x - i as f32, i)
}

#[inline(always)]
fn wrap_periodic(x: i32, width: i32) -> i32 {
    let mut x = x % width;
    if x < 0 {
        x += width;
    }
    x
}

#[inline(always)]
fn wrap_clamp(x: i32, width: i32) -> i32 {
    clamp(x, 0, width - 1)
}

#[inline(always)]
fn wrap_mirror(x: i32, width: i32) -> i32 {
    let m = x.wrapping_add((x < 0) as i32).wrapping_abs() % (2 * width);
    if m >= width {
        return 2 * width - m - 1;
    }
    m
}

/* Wrap a single sample index, returns false if the sample is in the clip region. */
#[inline(always)]
fn wrap_closest(extension: ExtensionType, x: &mut i32, width: i32) -> bool {
    match extension {
        EXTENSION_REPEAT => {
            *x = wrap_periodic(*x, width);
            true
        }
        EXTENSION_CLIP => *x >= 0 && *x < width,
        EXTENSION_EXTEND => {
            *x = wrap_clamp(*x, width);
            true
        }
        EXTENSION_MIRROR => {
            *x = wrap_mirror(*x, width);
            true
        }
        _ => {
            debug_assert!(false);
            false
        }
    }
}

/* Clip indices are not wrapped, out of bounds reads are handled by read_clip. */
#[inline(always)]
fn wrap_linear(extension: ExtensionType, x: &mut i32, nx: &mut i32, width: i32) -> bool {
    match extension {
        EXTENSION_REPEAT => {
            *x = wrap_periodic(*x, width);
            *nx = wrap_periodic(*x + 1, width);
            true
        }
        EXTENSION_CLIP => {
            /* No linear samples are inside the clip region. */
            *nx = x.wrapping_add(1);
            !(*x < -1 || *x >= width)
        }
        EXTENSION_EXTEND => {
            *nx = wrap_clamp(x.wrapping_add(1), width);
            *x = wrap_clamp(*x, width);
            true
        }
        EXTENSION_MIRROR => {
            *nx = wrap_mirror(x.wrapping_add(1), width);
            *x = wrap_mirror(*x, width);
            true
        }
        _ => {
            debug_assert!(false);
            false
        }
    }
}

#[inline(always)]
fn wrap_cubic(extension: ExtensionType, x: &mut i32, px: &mut i32, nx: &mut i32, nnx: &mut i32, width: i32) -> bool {
    match extension {
        EXTENSION_REPEAT => {
            *x = wrap_periodic(*x, width);
            *px = wrap_periodic(*x - 1, width);
            *nx = wrap_periodic(*x + 1, width);
            *nnx = wrap_periodic(*x + 2, width);
            true
        }
        EXTENSION_CLIP => {
            /* No cubic samples are inside the clip region. */
            *px = x.wrapping_sub(1);
            *nx = x.wrapping_add(1);
            *nnx = x.wrapping_add(2);
            !(*x < -2 || *x > width)
        }
        EXTENSION_EXTEND => {
            *px = wrap_clamp(x.wrapping_sub(1), width);
            *nx = wrap_clamp(x.wrapping_add(1), width);
            *nnx = wrap_clamp(x.wrapping_add(2), width);
            *x = wrap_clamp(*x, width);
            true
        }
        EXTENSION_MIRROR => {
            *px = wrap_mirror(x.wrapping_sub(1), width);
            *nx = wrap_mirror(x.wrapping_add(1), width);
            *nnx = wrap_mirror(x.wrapping_add(2), width);
            *x = wrap_mirror(*x, width);
            true
        }
        _ => {
            debug_assert!(false);
            false
        }
    }
}

/* ********  2D interpolation ******** */

#[inline(always)]
fn interp_closest<T: Texel>(info: &KernelImageInfo, data: &[T::TexT], x: f32, y: f32) -> T::OutT {
    let width = info.width as i32;
    let height = info.height as i32;
    let (_, mut ix) = frac(x);
    let (_, mut iy) = frac(y);
    if !wrap_closest(info.extension_s as i32, &mut ix, width) || !wrap_closest(info.extension_t as i32, &mut iy, height)
    {
        return make_zero();
    }

    read::<T>(data, ix, iy, width)
}

#[inline(always)]
fn interp_linear<T: Texel>(info: &KernelImageInfo, data: &[T::TexT], x: f32, y: f32) -> T::OutT {
    let width = info.width as i32;
    let height = info.height as i32;

    /* A -0.5 offset is used to center the linear samples around the sample point. */
    let (mut nix, mut niy) = (0, 0);
    let (tx, mut ix) = frac(x - 0.5);
    let (ty, mut iy) = frac(y - 0.5);

    if !wrap_linear(info.extension_s as i32, &mut ix, &mut nix, width)
        || !wrap_linear(info.extension_t as i32, &mut iy, &mut niy, height)
    {
        return make_zero();
    }

    if info.extension_s as i32 == EXTENSION_CLIP || info.extension_t as i32 == EXTENSION_CLIP {
        return read_clip::<T>(data, ix, iy, width, height) * ((1.0 - ty) * (1.0 - tx))
            + read_clip::<T>(data, nix, iy, width, height) * ((1.0 - ty) * tx)
            + read_clip::<T>(data, ix, niy, width, height) * (ty * (1.0 - tx))
            + read_clip::<T>(data, nix, niy, width, height) * (ty * tx);
    }

    read::<T>(data, ix, iy, width) * ((1.0 - ty) * (1.0 - tx))
        + read::<T>(data, nix, iy, width) * ((1.0 - ty) * tx)
        + read::<T>(data, ix, niy, width) * (ty * (1.0 - tx))
        + read::<T>(data, nix, niy, width) * (ty * tx)
}

#[inline(always)]
fn interp_cubic<T: Texel>(info: &KernelImageInfo, data: &[T::TexT], x: f32, y: f32) -> T::OutT {
    let width = info.width as i32;
    let height = info.height as i32;

    /* A -0.5 offset is used to center the cubic samples around the sample point. */
    let (tx, mut ix) = frac(x - 0.5);
    let (ty, mut iy) = frac(y - 0.5);

    let (mut pix, mut piy) = (0, 0);
    let (mut nix, mut niy) = (0, 0);
    let (mut nnix, mut nniy) = (0, 0);

    if !wrap_cubic(info.extension_s as i32, &mut ix, &mut pix, &mut nix, &mut nnix, width)
        || !wrap_cubic(info.extension_t as i32, &mut iy, &mut piy, &mut niy, &mut nniy, height)
    {
        return make_zero();
    }

    let xc = [pix, ix, nix, nnix];
    let yc = [piy, iy, niy, nniy];

    let u = set_cubic_spline_weights(tx);
    let v = set_cubic_spline_weights(ty);

    let data = |x: usize, y: usize| read_clip::<T>(data, xc[x], yc[y], width, height);
    let term =
        |col: usize| (data(0, col) * u[0] + data(1, col) * u[1] + data(2, col) * u[2] + data(3, col) * u[3]) * v[col];
    /* Actual interpolation. */
    term(0) + term(1) + term(2) + term(3)
}

#[inline(always)]
fn interp<T: Texel>(info: &KernelImageInfo, data: &[u8], x: f32, y: f32) -> T::OutT {
    let data = cast_slice::<u8, T::TexT>(data);
    match info.interpolation as i32 {
        INTERPOLATION_CLOSEST => interp_closest::<T>(info, data, x, y),
        INTERPOLATION_LINEAR => interp_linear::<T>(info, data, x, y),
        _ => interp_cubic::<T>(info, data, x, y),
    }
}

/// `sd` gives and gets the random numbers for the choice of the mip level of images in tiles.
pub fn kernel_image_interp(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    image_texture_id: i32,
    mut uv: Dual2,
    missing_rgba: Float4,
) -> Float4 {
    if image_texture_id == KERNEL_IMAGE_NONE {
        return missing_rgba;
    }

    let tex = &kernel_data_fetch!(kg, image_textures, image_texture_id);
    let info_id;
    let mut xy = zero_float2();

    if tex.tile_descriptor_offset != u32::MAX {
        /* Wrapping. */
        if !kernel_image_tile_wrap(tex.extension_s as i32, tex.extension_t as i32, &mut uv.val) {
            return zero_float4();
        }
        /* Tile mapping */
        let tile_descriptor = kernel_image_tile_map(kg, sd, tex, uv, &mut xy);

        if !kernel_tile_descriptor_loaded(tile_descriptor) {
            return if tile_descriptor == KERNEL_TILE_LOAD_FAILED { missing_rgba } else { tex.average_color };
        }

        info_id = kernel_tile_descriptor_image_info_id(tile_descriptor);
    } else {
        /* Full image sampling. */
        if tex.image_info_id == KERNEL_IMAGE_NONE as u32 {
            return missing_rgba;
        }

        /* Convert to pixel space. */
        info_id = tex.image_info_id;
        let info = &kernel_data_fetch!(kg, image_info, info_id);
        xy = make_float2(uv.val.x * info.width as f32, uv.val.y * info.height as f32);
    }

    let info = &kernel_data_fetch!(kg, image_info, info_id);
    let data = kernel_data_fetch!(kg, images, info_id);
    if data.is_empty() {
        return zero_float4();
    }

    let grey = |f: f32| make_float4(f, f, f, 1.0);

    match info.data_type as i32 {
        IMAGE_DATA_TYPE_HALF => grey(interp::<TexelHalf>(info, data, xy.x, xy.y)),
        IMAGE_DATA_TYPE_BYTE => grey(interp::<TexelByte>(info, data, xy.x, xy.y)),
        IMAGE_DATA_TYPE_USHORT => grey(interp::<TexelUshort>(info, data, xy.x, xy.y)),
        IMAGE_DATA_TYPE_FLOAT => grey(interp::<TexelFloat>(info, data, xy.x, xy.y)),
        IMAGE_DATA_TYPE_HALF4 => interp::<TexelHalf4>(info, data, xy.x, xy.y),
        IMAGE_DATA_TYPE_BYTE4 => interp::<TexelByte4>(info, data, xy.x, xy.y),
        IMAGE_DATA_TYPE_USHORT4 => interp::<TexelUshort4>(info, data, xy.x, xy.y),
        IMAGE_DATA_TYPE_FLOAT4 => interp::<TexelFloat4>(info, data, xy.x, xy.y),
        _ => {
            debug_assert!(false);
            missing_rgba
        }
    }
}

pub fn kernel_image_interp_with_udim(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    udim_id: i32,
    mut uv: Dual2,
    missing_rgba: Float4,
) -> Float4 {
    let image_texture_id = kernel_image_udim_map(kg, udim_id, &mut uv.val);
    if image_texture_id == KERNEL_IMAGE_NONE {
        return missing_rgba;
    }
    kernel_image_interp(kg, sd, image_texture_id, uv, missing_rgba)
}
