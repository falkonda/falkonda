/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/image.h` and `util/image_impl.h`: numbers of pictures, and smaller copies of them.

use render_kernel::pod::Pod;
use render_math::half::{Half, float_to_half_image, half_is_finite, half_to_float_image};

/// A type that pixels are stored in.
pub trait ImageNumber: Pod + PartialEq {
    /// Cast input pixel from unknown storage to float.
    fn to_float(self) -> f32;
    /// Cast float value to output pixel type.
    fn from_float(value: f32) -> Self;
    /// Multiply image pixels in native data format.
    fn multiply_native(a: Self, b: Self) -> Self;
    /// Test if value is finite, in native data format.
    fn is_finite(self) -> bool;
}

impl ImageNumber for f32 {
    fn to_float(self) -> f32 {
        self
    }
    fn from_float(value: f32) -> Self {
        value
    }
    fn multiply_native(a: Self, b: Self) -> Self {
        a * b
    }
    fn is_finite(self) -> bool {
        f32::is_finite(self)
    }
}

impl ImageNumber for u8 {
    fn to_float(self) -> f32 {
        self as f32 / 255.0
    }
    fn from_float(value: f32) -> Self {
        if value < 0.0 {
            return 0;
        }
        if value > (1.0 - 0.5 / 255.0) {
            return 255;
        }
        ((255.0 * value) + 0.5) as u8
    }
    fn multiply_native(a: Self, b: Self) -> Self {
        ((a as u32 * b as u32) / 255) as u8
    }
    fn is_finite(self) -> bool {
        true
    }
}

impl ImageNumber for u16 {
    fn to_float(self) -> f32 {
        self as f32 / 65535.0
    }
    fn from_float(value: f32) -> Self {
        if value < 0.0 {
            return 0;
        }
        if value > (1.0 - 0.5 / 65535.0) {
            return 65535;
        }
        ((65535.0 * value) + 0.5) as u16
    }
    fn multiply_native(a: Self, b: Self) -> Self {
        ((a as u32 * b as u32) / 65535) as u16
    }
    fn is_finite(self) -> bool {
        true
    }
}

impl ImageNumber for Half {
    fn to_float(self) -> f32 {
        half_to_float_image(self)
    }
    fn from_float(value: f32) -> Self {
        float_to_half_image(value)
    }
    fn multiply_native(a: Self, b: Self) -> Self {
        float_to_half_image(half_to_float_image(a) * half_to_float_image(b))
    }
    fn is_finite(self) -> bool {
        half_is_finite(self)
    }
}

/// `half(float)` of Imath, for numbers from 0 to 1: the nearest half, of two equally near ones the even one.
fn nearest_half(value: f32) -> Half {
    let bits = value.to_bits();
    debug_assert!((0.0..=1.0).contains(&value));
    let exponent = (bits >> 23) as i32 - 127;
    let mantissa = (bits & 0x7fffff) | 0x800000;
    /* Bits that do not fit; more of them for numbers too small for a normal half. */
    let shift = if exponent >= -14 { 13 } else { 13 + (-14 - exponent) as u32 };
    if shift > 24 {
        return Half(0);
    }
    let cut = mantissa >> shift;
    let rest = mantissa & ((1 << shift) - 1);
    let middle = 1 << (shift - 1);
    let rounded = cut + (rest > middle || (rest == middle && cut & 1 == 1)) as u32;
    /* The leading bit of a normal number adds one to the exponent. */
    let base = if exponent >= -14 { ((exponent + 14) as u32) << 10 } else { 0 };
    Half((base + rounded) as u16)
}

/// How OpenImageIO turns whole numbers of a file into halves.
pub trait FileNumber: Copy {
    fn file_to_half(self) -> Half;
}
impl FileNumber for u8 {
    fn file_to_half(self) -> Half {
        nearest_half(self as f32 * (1.0 / 255.0))
    }
}
impl FileNumber for u16 {
    fn file_to_half(self) -> Half {
        nearest_half(self as f32 * (1.0 / 65535.0))
    }
}

fn util_image_downscale_sample<T: ImageNumber>(
    pixels: &[T],
    (width, height): (usize, usize),
    components: usize,
    kernel_size: usize,
    (x, y): (f32, f32),
    result: &mut [T],
) {
    let (ix, iy) = (x as usize, y as usize);
    /* TODO(sergey): Support something smarter than box filer. */
    let mut accum = [0.0f32; 4];
    let mut count = 0;
    for ny in (iy..iy + kernel_size).take_while(|ny| *ny < height) {
        for nx in (ix..ix + kernel_size).take_while(|nx| *nx < width) {
            let pixel = &pixels[(ny * width + nx) * components..][..components];
            for (sum, value) in accum.iter_mut().zip(pixel) {
                *sum += value.to_float();
            }
            count += 1;
        }
    }
    if count != 0 {
        let inv_count = 1.0 / count as f32;
        for (out, sum) in result.iter_mut().zip(accum) {
            *out = T::from_float(sum * inv_count);
        }
    } else {
        result.fill(T::zeroed());
    }
}

/// Only for `scale_factor` below 1. Gives the pixels, width and height.
pub fn util_image_resize_pixels<T: ImageNumber>(
    input_pixels: &[T],
    (input_width, input_height): (usize, usize),
    components: usize,
    scale_factor: f32,
) -> (Vec<T>, usize, usize) {
    assert!(scale_factor > 0.0 && scale_factor < 1.0);
    /* First of all, we calculate output image dimensions.
     * We clamp them to be 1 pixel at least so we do not generate degenerate
     * image.
     */
    let output_width = ((input_width as f32 * scale_factor) as usize).max(1);
    let output_height = ((input_height as f32 * scale_factor) as usize).max(1);

    let inv_scale_factor = 1.0 / scale_factor;
    let kernel_size = (inv_scale_factor + 0.5) as usize;
    let mut output_pixels = vec![T::zeroed(); output_width * output_height * components];
    for (i, result) in output_pixels.chunks_exact_mut(components).enumerate() {
        let (x, y) = (i % output_width, i / output_width);
        util_image_downscale_sample(
            input_pixels,
            (input_width, input_height),
            components,
            kernel_size,
            (x as f32 * inv_scale_factor, y as f32 * inv_scale_factor),
            result,
        );
    }
    (output_pixels, output_width, output_height)
}
