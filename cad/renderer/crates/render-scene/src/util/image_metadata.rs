/* SPDX-FileCopyrightText: 2011-2026 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/image_metadata.h` and `util/image_metadata.cpp`: what is known of a picture, and its pixels in a form the
//! kernel can read. Volumes and files with tiles and mipmaps ("texture cache") are left out: of a file with tiles the
//! whole picture is loaded.

use render_kernel::types_image::*;
use render_math::half::Half;
use render_math::*;

use super::colorspace::*;
use super::image::{FileNumber, ImageNumber};
use super::image_io::{self, Format};
use crate::graph::UString;

/// Pixels of an image, one of the types the kernel knows.
#[derive(Clone, Debug, PartialEq)]
pub enum ImagePixels {
    Byte(Vec<u8>),
    Ushort(Vec<u16>),
    Half(Vec<Half>),
    Float(Vec<f32>),
}

/// Image MetaData
///
/// Information about the image that is available before the image pixels are loaded.
/// This can be filled by an image loaded from a file, but is also used for
/// custom image loaders that may e.g. load an image from memory or auto generate it.
#[derive(Clone, Debug)]
pub struct ImageMetaData {
    /* Input image dimensions and format. */
    pub channels: usize,
    pub width: usize,
    pub height: usize,
    pub type_: ImageDataType,

    /// Input colorspace hints.
    pub colorspace_file_hint: UString,

    pub has_tiles_and_mipmaps: bool,
    pub average_color: Float4,

    /* Auto determined by finalize. */
    pub colorspace: UString,
    pub is_compressible_as_srgb: bool,
    pub is_unassociated_alpha: bool,
    pub ignore_alpha: bool,
    pub is_channel_packed: bool,
}

impl Default for ImageMetaData {
    fn default() -> Self {
        ImageMetaData {
            channels: 0,
            width: 0,
            height: 0,
            type_: IMAGE_DATA_NUM_TYPES,
            colorspace_file_hint: UString::new(),
            has_tiles_and_mipmaps: false,
            average_color: zero_float4(),
            colorspace: U_COLORSPACE_SCENE_LINEAR.into(),
            is_compressible_as_srgb: false,
            is_unassociated_alpha: false,
            ignore_alpha: false,
            is_channel_packed: false,
        }
    }
}

impl ImageMetaData {
    pub fn is_float(&self) -> bool {
        matches!(
            self.type_,
            IMAGE_DATA_TYPE_FLOAT | IMAGE_DATA_TYPE_FLOAT4 | IMAGE_DATA_TYPE_HALF | IMAGE_DATA_TYPE_HALF4
        )
    }

    pub fn is_rgba(&self) -> bool {
        matches!(
            self.type_,
            IMAGE_DATA_TYPE_BYTE4 | IMAGE_DATA_TYPE_USHORT4 | IMAGE_DATA_TYPE_HALF4 | IMAGE_DATA_TYPE_FLOAT4
        )
    }

    /// Finalize image metadata, with optional user provided alpha type and colorspace. Gives a warning for people if the
    /// colour space is not known.
    pub fn finalize(&mut self, alpha_type: ImageAlphaType, config: ColorSpaceConfig) -> Option<String> {
        /* Convert used specified color spaces to one we know how to handle. */
        let (colorspace, warning) = ColorSpaceManager::detect_known_colorspace(
            &self.colorspace,
            &self.colorspace_file_hint,
            self.is_float(),
            config,
        );
        self.colorspace = colorspace;

        if self.colorspace == U_COLORSPACE_SCENE_LINEAR || self.colorspace == U_COLORSPACE_DATA {
            /* Nothing to do. */
        } else if self.colorspace == U_COLORSPACE_SCENE_LINEAR_SRGB {
            /* Keep sRGB colorspace stored as sRGB, to save memory and/or loading time
             * for the common case of 8bit sRGB images like PNG. */
            self.is_compressible_as_srgb = true;
        } else {
            /* If colorspace conversion needed, use half instead of short so we can
             * represent HDR values that might result from conversion. */
            if self.type_ == IMAGE_DATA_TYPE_BYTE || self.type_ == IMAGE_DATA_TYPE_USHORT {
                self.type_ = IMAGE_DATA_TYPE_HALF;
            } else if self.type_ == IMAGE_DATA_TYPE_BYTE4 || self.type_ == IMAGE_DATA_TYPE_USHORT4 {
                self.type_ = IMAGE_DATA_TYPE_HALF4;
            }
        }

        self.ignore_alpha = alpha_type == IMAGE_ALPHA_IGNORE;
        self.is_channel_packed = alpha_type == IMAGE_ALPHA_CHANNEL_PACKED;

        /* No alpha conversion needed for data, associated, no alpha or channel packed. */
        if ColorSpaceManager::colorspace_is_data(&self.colorspace, config)
            || alpha_type == IMAGE_ALPHA_ASSOCIATED
            || alpha_type == IMAGE_ALPHA_IGNORE
            || alpha_type == IMAGE_ALPHA_CHANNEL_PACKED
        {
            self.is_unassociated_alpha = false;
        }
        /* Always convert if explicitly specified as unassociated. */
        else if alpha_type == IMAGE_ALPHA_UNASSOCIATED {
            self.is_unassociated_alpha = true;
        } else {
            /* Leave automatically detected is_unassociated_alpha unchanged. */
        }

        /* Convert average color to scene linear colorspace. */
        if !is_zero(self.average_color)
            && self.colorspace != U_COLORSPACE_DATA
            && self.colorspace != U_COLORSPACE_SCENE_LINEAR
        {
            if self.colorspace == U_COLORSPACE_SCENE_LINEAR_SRGB {
                self.average_color = color_srgb_to_linear_v4(self.average_color);
            } else {
                let Float4 { x, y, z, w } = self.average_color;
                let mut color = [x, y, z, w];
                let ignore_alpha = self.ignore_alpha || self.is_channel_packed;
                ColorSpaceManager::to_scene_linear(&self.colorspace, &mut color, true, false, ignore_alpha);
                self.average_color = make_float4(color[0], color[1], color[2], color[3]);
            }
        }
        warning
    }

    /// `oiio_load_metadata`, from the bytes of a file.
    pub fn load_metadata(&mut self, file: &[u8]) -> image_io::Result<()> {
        let spec = image_io::read_spec(file)?;
        self.width = spec.width;
        self.height = spec.height;
        self.is_compressible_as_srgb = false;

        /* set type and channels */
        self.channels = spec.nchannels;
        let (four, one) = match spec.format {
            Format::HALF => (IMAGE_DATA_TYPE_HALF4, IMAGE_DATA_TYPE_HALF),
            Format::FLOAT => (IMAGE_DATA_TYPE_FLOAT4, IMAGE_DATA_TYPE_FLOAT),
            Format::USHORT => (IMAGE_DATA_TYPE_USHORT4, IMAGE_DATA_TYPE_USHORT),
            Format::UINT8 => (IMAGE_DATA_TYPE_BYTE4, IMAGE_DATA_TYPE_BYTE),
        };
        self.type_ = if self.channels > 1 { four } else { one };

        self.colorspace_file_hint = spec.colorspace.into();
        self.is_unassociated_alpha = spec.unassociated_alpha;
        Ok(())
    }

    /// `oiio_load_pixels` and `conform_pixels`: the pixels of a file as the kernel reads them, the lowest row first.
    pub fn load_pixels(&self, file: &[u8]) -> image_io::Result<ImagePixels> {
        use image_io::Pixels;

        let changed = || Err(image_io::ImageError::Broken("it is another picture than before".into()));
        let (spec, pixels) = image_io::read_pixels(file)?;
        if (spec.width, spec.height, spec.nchannels) != (self.width, self.height, self.channels) {
            return changed();
        }
        Ok(match (self.type_, pixels) {
            (IMAGE_DATA_TYPE_BYTE | IMAGE_DATA_TYPE_BYTE4, Pixels::Byte(p)) => {
                ImagePixels::Byte(self.conform_pixels(&p, true))
            }
            (IMAGE_DATA_TYPE_USHORT | IMAGE_DATA_TYPE_USHORT4, Pixels::Ushort(p)) => {
                ImagePixels::Ushort(self.conform_pixels(&p, true))
            }
            (IMAGE_DATA_TYPE_HALF | IMAGE_DATA_TYPE_HALF4, Pixels::Half(p)) => {
                ImagePixels::Half(self.conform_pixels(&p, true))
            }
            (IMAGE_DATA_TYPE_HALF | IMAGE_DATA_TYPE_HALF4, Pixels::Byte(p)) => {
                ImagePixels::Half(self.conform_pixels(&to_half(&p), true))
            }
            (IMAGE_DATA_TYPE_HALF | IMAGE_DATA_TYPE_HALF4, Pixels::Ushort(p)) => {
                ImagePixels::Half(self.conform_pixels(&to_half(&p), true))
            }
            (IMAGE_DATA_TYPE_FLOAT | IMAGE_DATA_TYPE_FLOAT4, Pixels::Float(p)) => {
                ImagePixels::Float(self.conform_pixels(&p, true))
            }
            _ => return changed(),
        })
    }

    /// Modify pixel data to conform to formats known to the kernel. That means 1 or 4 channels,
    /// a known ImageDataType, associated alpha and no NaN or infinite values.
    pub fn conform_pixels<T: ImageNumber>(&self, pixels: &[T], flip_y: bool) -> Vec<T> {
        let channels = self.channels;
        let row = self.width * channels;
        let is_rgba = self.is_rgba();
        let one = T::from_float(1.0);

        /* The kernel can handle 1 and 4 channel images. Anything that is not a single
         * channel image is converted to RGBA format. */
        let mut out = Vec::with_capacity(self.width * self.height * if is_rgba { 4 } else { 1 });
        for y in 0..self.height {
            let y = if flip_y { self.height - 1 - y } else { y };
            for pixel in pixels[y * row..][..row].chunks_exact(channels) {
                if !is_rgba {
                    out.push(pixel[0]);
                    continue;
                }
                out.extend(match channels {
                    1 => [pixel[0], pixel[0], pixel[0], one],
                    2 => [pixel[0], pixel[0], pixel[0], pixel[1]],
                    3 => [pixel[0], pixel[1], pixel[2], one],
                    _ => [pixel[0], pixel[1], pixel[2], pixel[3]],
                });
            }
        }

        if is_rgba {
            /* Associate alpha, after conversion to RGBA so it works for
             * grayscale + alpha too. */
            if self.is_unassociated_alpha && channels != 3 {
                for pixel in out.chunks_exact_mut(4) {
                    let alpha = pixel[3];
                    for value in &mut pixel[..3] {
                        *value = T::multiply_native(*value, alpha);
                    }
                }
            }

            /* Disable alpha if requested by the user. */
            if self.ignore_alpha {
                out.chunks_exact_mut(4).for_each(|pixel| pixel[3] = one);
            }
        }

        if self.colorspace == U_COLORSPACE_SRGB {
            /* Convert to scene linear. */
            ColorSpaceManager::to_scene_linear(
                &self.colorspace,
                &mut out,
                is_rgba,
                self.is_compressible_as_srgb,
                self.ignore_alpha || self.is_channel_packed,
            );
        }

        /* Make sure we don't have buggy values.
         *
         * For RGBA buffers we put all channels to 0 if either of them is not
         * finite. This way we avoid possible artifacts caused by fully changed
         * hue. */
        for pixel in out.chunks_exact_mut(if is_rgba { 4 } else { 1 }) {
            if pixel.iter().any(|value| !value.is_finite()) {
                pixel.fill(T::zeroed());
            }
        }
        out
    }
}

fn to_half<T: FileNumber>(pixels: &[T]) -> Vec<Half> {
    pixels.iter().map(|value| value.file_to_half()).collect()
}
