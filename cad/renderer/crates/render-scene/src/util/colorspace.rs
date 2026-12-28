/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/colorspace.h` and `util/colorspace.cpp` without OpenColorIO: numbers of the scene are linear with the
//! primaries of Rec. 709, and the colour spaces with a fixed meaning are known.

use render_math::*;

use super::image::ImageNumber;
use crate::graph::UString;

/* Builtin colorspaces. The automatic one is the empty text. */
pub const U_COLORSPACE_DATA: &str = "data";
pub const U_COLORSPACE_SCENE_LINEAR: &str = "scene_linear";
pub const U_COLORSPACE_SCENE_LINEAR_SRGB: &str = "scene_linear_srgb";
pub const U_COLORSPACE_SRGB: &str = "__builtin_srgb";

/// What an image without a stated colour space holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorSpaceConfig {
    /// What the original does when it was built without OpenColorIO: sRGB for whole numbers, linear for floats, unless the
    /// file says something else.
    #[default]
    Builtin,
    /// The program `cycles` on its own: with the "raw" configuration every image is data.
    Raw,
}

pub struct ColorSpaceManager;

impl ColorSpaceManager {
    pub fn colorspace_is_data(colorspace: &str, config: ColorSpaceConfig) -> bool {
        /* The only colour space of the "raw" configuration, and its role. OpenColorIO does not look at the case. */
        let is_raw = |name| config == ColorSpaceConfig::Raw && colorspace.eq_ignore_ascii_case(name);
        colorspace == U_COLORSPACE_DATA || is_raw("raw") || is_raw("default")
    }

    /// Gives one of the builtin colour spaces, and a warning for people if the wanted one is not known.
    pub fn detect_known_colorspace(
        colorspace: &str,
        file_colorspace: &str,
        is_float: bool,
        config: ColorSpaceConfig,
    ) -> (UString, Option<String>) {
        match colorspace {
            "" if config == ColorSpaceConfig::Raw => (U_COLORSPACE_DATA.into(), None),
            "" => {
                let is_srgb =
                    !is_float || file_colorspace == "srgb_rec709_scene" || file_colorspace == "srgb_rec709_display";
                /* As the working space is Rec.709, scene_linear_srgb is more efficient since
                 * the matrix transform can be skipped. */
                let known = if is_srgb { U_COLORSPACE_SCENE_LINEAR_SRGB } else { U_COLORSPACE_SCENE_LINEAR };
                (known.into(), None)
            }
            U_COLORSPACE_SRGB | U_COLORSPACE_SCENE_LINEAR | U_COLORSPACE_SCENE_LINEAR_SRGB | U_COLORSPACE_DATA => {
                (colorspace.into(), None)
            }
            _ if Self::colorspace_is_data(colorspace, config) => (U_COLORSPACE_DATA.into(), None),
            _ => (
                U_COLORSPACE_SCENE_LINEAR.into(),
                Some(format!("colour space \"{colorspace}\" not found, using scene linear instead")),
            ),
        }
    }

    /// From `__builtin_srgb`, the only one that needs work. `pixels`: rows without gaps, 4 numbers per pixel or 1.
    pub fn to_scene_linear<T: ImageNumber>(
        colorspace: &str,
        pixels: &mut [T],
        is_rgba: bool,
        compress_as_srgb: bool,
        ignore_alpha: bool,
    ) {
        let expand_from_srgb = colorspace == U_COLORSPACE_SRGB;
        if is_rgba {
            processor_apply_pixels_rgba(pixels, compress_as_srgb, expand_from_srgb, ignore_alpha);
        } else {
            processor_apply_pixels_grayscale(pixels, compress_as_srgb, expand_from_srgb);
        }
    }

    pub fn get_xyz_to_rec709() -> Transform {
        /* Default to ITU-BT.709 in case no appropriate transform found.
         * Note XYZ here is defined as having a D65 white point.
         *
         * Dumped from OpenColorIO so it matches those transforms exactly, same as
         * XYZ_TO_REC709 in Blender. */
        make_transform(
            3.2409699, -1.5373832, -0.4986108, 0.0, //
            -0.9692436, 1.8759675, 0.0415551, 0.0, //
            0.0556301, -0.2039770, 1.0569715, 0.0,
        )
    }

    pub fn get_xyz_to_scene_linear_rgb() -> Transform {
        Self::get_xyz_to_rec709()
    }
}

fn processor_apply_pixels_rgba<T: ImageNumber>(
    pixels: &mut [T],
    compress_as_srgb: bool,
    expand_from_srgb: bool,
    ignore_alpha: bool,
) {
    for pixel in pixels.chunks_exact_mut(4) {
        let mut value =
            make_float4(pixel[0].to_float(), pixel[1].to_float(), pixel[2].to_float(), pixel[3].to_float());
        let has_alpha = !ignore_alpha && !(value.w <= 0.0 || value.w == 1.0);

        if has_alpha {
            let inv_alpha = 1.0 / value.w;
            value.x *= inv_alpha;
            value.y *= inv_alpha;
            value.z *= inv_alpha;
        }

        if expand_from_srgb {
            value = color_srgb_to_linear_v4(value);
        }

        if compress_as_srgb {
            value = color_linear_to_srgb_v4(value);
        }

        if has_alpha {
            value.x *= value.w;
            value.y *= value.w;
            value.z *= value.w;
        }

        pixel[0] = T::from_float(value.x);
        pixel[1] = T::from_float(value.y);
        pixel[2] = T::from_float(value.z);
        pixel[3] = T::from_float(value.w);
    }
}

fn processor_apply_pixels_grayscale<T: ImageNumber>(pixels: &mut [T], compress_as_srgb: bool, expand_from_srgb: bool) {
    for pixel in pixels {
        let mut f = pixel.to_float();
        if expand_from_srgb {
            f = color_srgb_to_linear(f);
        }
        /* Through 3 channels, as OpenColorIO wants it; the average is not always the same number. */
        f = average(make_float3(f, f, f));
        if compress_as_srgb {
            f = color_linear_to_srgb(f);
        }
        *pixel = T::from_float(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers of the original: with its "raw" configuration (scenes 300000 and more of `tools/scene-fuzz.sh` ask for all
    /// of these names), and without OpenColorIO.
    #[test]
    fn known_names() {
        let known = |name: &str, config| {
            let (known, warning) = ColorSpaceManager::detect_known_colorspace(name, "", false, config);
            (known.to_string(), warning.is_some())
        };
        for name in ["", "data", "raw", "RAW", "Default"] {
            assert_eq!(known(name, ColorSpaceConfig::Raw), ("data".to_string(), false), "{name}");
        }
        /* What is found out by itself is data then, but its name does not say so. */
        assert!(!ColorSpaceManager::colorspace_is_data("", ColorSpaceConfig::Raw));
        assert_eq!(known("raw", ColorSpaceConfig::Builtin), ("scene_linear".to_string(), true));
        for config in [ColorSpaceConfig::Raw, ColorSpaceConfig::Builtin] {
            assert_eq!(known("Data", config), ("scene_linear".to_string(), true));
            assert_eq!(known("__builtin_srgb", config), ("__builtin_srgb".to_string(), false));
        }
    }
}
