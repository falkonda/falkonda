/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `integrator/pass_accessor.cpp` and `integrator/pass_accessor_cpu.cpp`: makes the pixels of a pass from the render
//! buffer.

use render_kernel::device::*;
use render_kernel::types::*;
use render_math::*;
use render_scene::pass::*;

use crate::buffers::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassAccessInfo {
    pub type_: PassType,
    pub mode: PassMode,
    pub include_albedo: bool,
    pub is_lightgroup: bool,
    pub offset: i32,

    pub use_sample_count: bool,

    /// For the shadow catcher matte pass: whether to approximate shadow catcher pass into its
    /// matte pass, so that both artificial objects and shadows can be alpha-overed onto a backdrop.
    pub use_approximate_shadow_catcher: bool,

    /// When approximate shadow catcher matte is used alpha-over the result on top of background.
    pub use_approximate_shadow_catcher_background: bool,

    pub show_active_pixels: bool,
}

impl PassAccessInfo {
    pub fn new(pass: &BufferPass) -> Self {
        PassAccessInfo {
            type_: pass.type_,
            mode: pass.mode,
            include_albedo: pass.include_albedo,
            is_lightgroup: !pass.lightgroup.is_empty(),
            offset: pass.offset,
            use_sample_count: true,
            use_approximate_shadow_catcher: false,
            use_approximate_shadow_catcher_background: false,
            show_active_pixels: false,
        }
    }

    pub fn get_info(&self) -> PassInfo {
        PassInfo::new(self.type_, self.mode, self.include_albedo, self.is_lightgroup)
    }
}

/// Where the pixels of a pass go.
pub enum Destination<'a> {
    /// Numbers. Pixel (x, y) of the window begins at `pixel_offset + (offset + y * width + x) * pixel_stride`.
    Float {
        pixels: &'a mut [f32],
        num_components: i32,
        /// Offset in pixels from the beginning of pixels storage.
        /// Allows to get pixels of render buffer into a partial slice of the destination.
        offset: usize,
        /// Offset in floats from the beginning of pixels storage.
        pixel_offset: usize,
        /// Number of floats per pixel. When zero is the same as `num_components`.
        pixel_stride: usize,
    },
    /// Half floats for the screen, with the overlays of the display.
    HalfRgba {
        pixels: &'a mut [Half4],
        offset: usize,
        /// Row stride in pixels. When zero is the same as the width of the window.
        stride: usize,
    },
}

impl<'a> Destination<'a> {
    /// Pixels one after the other.
    pub fn float(pixels: &'a mut [f32], num_components: i32) -> Self {
        Destination::Float { pixels, num_components, offset: 0, pixel_offset: 0, pixel_stride: 0 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PassError {
    /// The buffer does not have the pass, or not all passes that it is made from.
    Missing(PassType),
    /// This pass cannot be given with so many numbers per pixel.
    Components { type_: PassType, asked: i32 },
    /// The destination has too little room for the picture.
    TooSmall,
}

impl std::fmt::Display for PassError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PassError::Missing(type_) => write!(f, "the picture has no pass \"{}\"", pass_type_as_string(*type_)),
            PassError::Components { type_, asked } => {
                write!(f, "pass \"{}\" cannot be read with {asked} numbers per pixel", pass_type_as_string(*type_))
            }
            PassError::TooSmall => write!(f, "not enough room for the pixels of the pass"),
        }
    }
}

impl std::error::Error for PassError {}

type FloatFn = fn(&KernelFilmConvert, &[f32], &mut [f32], i32, i32, i32);
type HalfRgbaFn = fn(&KernelFilmConvert, &[f32], &mut [Half4], i32, i32);

pub struct PassAccessor {
    pub pass_access_info: PassAccessInfo,
    pub exposure: f32,
    pub num_samples: i32,
    pub threads: usize,
}

impl PassAccessor {
    /// Get pass data from the given render buffers, perform needed filtering, and store result into
    /// the pixels.
    ///
    /// `buffer_params` says which part of the buffer is used; without a lower resolution it is `render_buffers.params`.
    pub fn get_render_tile_pixels(
        &self,
        render_buffers: &RenderBuffers,
        buffer_params: &BufferParams,
        mut destination: Destination,
    ) -> Result<(), PassError> {
        let type_ = self.pass_access_info.type_;
        let mode = self.pass_access_info.mode;
        let pass_info = self.pass_access_info.get_info();
        let mut num_written_components = pass_info.num_components;

        let asked = match &destination {
            Destination::Float { num_components, .. } => Some(*num_components),
            Destination::HalfRgba { .. } => None,
        };
        self.check(&pass_info, buffer_params, &render_buffers.buffer, asked)?;
        /* The screen asks for as many as the pass has (`get_display_destination_template`), so that a pass without alpha
         * is opaque there, and a pass of one number keeps the overlay. */
        let dest_num_components = asked.unwrap_or(pass_info.num_components);

        macro_rules! convert {
            ($name:ident $half_rgba:ident) => {
                self.run_get_pass_kernel_processor(
                    render_buffers,
                    buffer_params,
                    &mut destination,
                    dest_num_components,
                    $name,
                    $half_rgba,
                )?
            };
        }

        if pass_info.num_components == 1 {
            if is_volume_guiding_pass(type_) {
                convert!(film_convert_rgbe film_convert_half_rgba_rgbe);
                num_written_components = 3;
            }
            /* Single channel passes. */
            else if mode == PassMode::DENOISED {
                /* Denoised passes store their final pixels, no need in special calculation. */
                convert!(film_convert_float film_convert_half_rgba_float);
            } else if type_ == PASS_DEPTH {
                convert!(film_convert_depth film_convert_half_rgba_depth);
            } else if type_ == PASS_MIST {
                convert!(film_convert_mist film_convert_half_rgba_mist);
            } else if type_ == PASS_VOLUME_MAJORANT {
                convert!(film_convert_volume_majorant film_convert_half_rgba_volume_majorant);
            } else if type_ == PASS_SAMPLE_COUNT {
                convert!(film_convert_sample_count film_convert_half_rgba_sample_count);
            } else {
                convert!(film_convert_float film_convert_half_rgba_float);
            }
        } else if type_ == PASS_MOTION {
            /* Motion pass. */
            convert!(film_convert_motion film_convert_half_rgba_motion);
        } else if type_ == PASS_CRYPTOMATTE {
            /* Cryptomatte pass. */
            convert!(film_convert_cryptomatte film_convert_half_rgba_cryptomatte);
        } else {
            /* RGB, RGBA and vector passes. */
            if type_ == PASS_SHADOW_CATCHER_MATTE && self.pass_access_info.use_approximate_shadow_catcher {
                /* Denoised matte with shadow needs to do calculation (will use denoised shadow catcher pass
                 * to approximate shadow with). */
                convert!(film_convert_shadow_catcher_matte_with_shadow
                    film_convert_half_rgba_shadow_catcher_matte_with_shadow);
            } else if type_ == PASS_SHADOW_CATCHER && mode != PassMode::DENOISED {
                /* Shadow catcher pass. */
                convert!(film_convert_shadow_catcher film_convert_half_rgba_shadow_catcher);
            } else if (pass_info.divide_type != PASS_NONE
                || pass_info.direct_type != PASS_NONE
                || pass_info.indirect_type != PASS_NONE)
                && mode != PassMode::DENOISED
            {
                /* RGB lighting passes that need to divide out color and/or sum direct and indirect.
                 * These can also optionally write alpha like the combined pass. */
                convert!(film_convert_light_path film_convert_half_rgba_light_path);
                num_written_components = 4;
            } else {
                /* Passes that need no special computation, or denoised passes that already
                 * had the computation done. */
                if pass_info.num_components == 3 {
                    convert!(film_convert_float3 film_convert_half_rgba_float3);

                    /* Use alpha for colors passes. */
                    if type_ == PASS_DIFFUSE_COLOR || type_ == PASS_GLOSSY_COLOR || type_ == PASS_TRANSMISSION_COLOR {
                        num_written_components = dest_num_components;
                    }
                } else if pass_info.num_components == 4 {
                    if dest_num_components == 3 {
                        /* Special case for denoiser access of RGBA passes ignoring alpha channel. */
                        convert!(film_convert_float3 film_convert_half_rgba_float3);
                    } else if type_ == PASS_COMBINED || type_ == PASS_SHADOW_CATCHER || type_ == PASS_SHADOW_CATCHER_MATTE
                    {
                        /* Passes with transparency as 4th component. */
                        convert!(film_convert_combined film_convert_half_rgba_combined);
                    } else {
                        /* Passes with alpha as 4th component. */
                        convert!(film_convert_float4 film_convert_half_rgba_float4);
                    }
                }
            }
        }

        pad_pixels(buffer_params, &mut destination, num_written_components);

        Ok(())
    }

    /// The original only looks at these things in builds for debugging, or not at all.
    fn check(
        &self,
        pass_info: &PassInfo,
        params: &BufferParams,
        buffer: &[f32],
        asked: Option<i32>,
    ) -> Result<(), PassError> {
        let info = &self.pass_access_info;
        let type_ = info.type_;
        let missing = |type_: PassType| Err(PassError::Missing(type_));
        if pass_info.num_components == 0 {
            return missing(type_);
        }
        if pass_info.is_written {
            if info.offset == PASS_UNUSED || info.offset + pass_info.num_components > params.pass_stride {
                return missing(type_);
            }
        } else {
            for part in [pass_info.direct_type, pass_info.indirect_type] {
                if part != PASS_NONE && params.get_pass_offset(part, PassMode::NOISY) == PASS_UNUSED {
                    return missing(part);
                }
            }
        }
        if info.mode != PassMode::DENOISED {
            let divide_type = pass_info.divide_type;
            if divide_type != PASS_NONE && params.get_pass_offset(divide_type, PassMode::NOISY) == PASS_UNUSED {
                return missing(divide_type);
            }
        }
        let has = |type_: PassType, mode: PassMode| params.get_pass_offset(type_, mode) != PASS_UNUSED;
        let with_shadow = type_ == PASS_SHADOW_CATCHER_MATTE && info.use_approximate_shadow_catcher;
        if with_shadow {
            if !has(PASS_SHADOW_CATCHER, info.mode) {
                return missing(PASS_SHADOW_CATCHER);
            }
            if info.use_approximate_shadow_catcher_background && !has(PASS_BACKGROUND, PassMode::NOISY) {
                return missing(PASS_BACKGROUND);
            }
        }
        if (type_ == PASS_SHADOW_CATCHER || with_shadow) && info.mode != PassMode::DENOISED {
            if !has(PASS_SHADOW_CATCHER_SAMPLE_COUNT, PassMode::NOISY) {
                return missing(PASS_SHADOW_CATCHER_SAMPLE_COUNT);
            }
            /* A scene without shadow catchers does not have the other passes. Then no pixel has samples of a catcher, and
             * the picture is white. */
            for part in [PASS_COMBINED, PASS_SHADOW_CATCHER_MATTE] {
                if !has(part, PassMode::NOISY) && any_shadow_catcher(params, buffer) {
                    return missing(part);
                }
            }
        }

        /* The screen takes every pass. */
        let Some(asked) = asked else { return Ok(()) };
        let four_only = type_ == PASS_MOTION || type_ == PASS_CRYPTOMATTE;
        let fits = match pass_info.num_components {
            1 if !is_volume_guiding_pass(type_) => (1..=4).contains(&asked),
            _ if four_only => asked == 4,
            _ => asked == 3 || asked == 4,
        };
        if !fits {
            return Err(PassError::Components { type_, asked });
        }
        Ok(())
    }

    fn init_kernel_film_convert(
        &self,
        buffer_params: &BufferParams,
        num_components: i32,
        pixel_stride: i32,
    ) -> KernelFilmConvert {
        let info = &self.pass_access_info;
        let pass_info = info.get_info();
        let offset = |type_: PassType| buffer_params.get_pass_offset(type_, PassMode::NOISY);

        let mut kfilm_convert = KernelFilmConvert {
            pass_offset: info.offset,
            pass_stride: buffer_params.pass_stride,

            pass_use_exposure: pass_info.use_exposure as i32,
            pass_use_filter: pass_info.use_filter as i32,

            pass_indirect: offset(pass_info.indirect_type),
            pass_divide: offset(pass_info.divide_type),

            pass_combined: offset(PASS_COMBINED),
            pass_sample_count: offset(PASS_SAMPLE_COUNT),
            pass_adaptive_aux_buffer: offset(PASS_ADAPTIVE_AUX_BUFFER),
            pass_motion_weight: offset(PASS_MOTION_WEIGHT),
            pass_shadow_catcher: buffer_params.get_pass_offset(PASS_SHADOW_CATCHER, info.mode),
            pass_shadow_catcher_sample_count: offset(PASS_SHADOW_CATCHER_SAMPLE_COUNT),
            pass_shadow_catcher_matte: buffer_params.get_pass_offset(PASS_SHADOW_CATCHER_MATTE, info.mode),

            /* Background is not denoised, so always use noisy pass. */
            pass_background: offset(PASS_BACKGROUND),
            ..Default::default()
        };
        if pass_info.direct_type != PASS_NONE {
            kfilm_convert.pass_offset = offset(pass_info.direct_type);
        }

        /* If we have a sample count pass, we must perform the division in the kernel instead
         * (unless the sample count pass is the one being read). */
        let divide_by_samples = info.type_ == PASS_SAMPLE_COUNT || kfilm_convert.pass_sample_count == PASS_UNUSED;
        if pass_info.use_filter && divide_by_samples {
            kfilm_convert.scale =
                if self.num_samples != 0 { pass_info.scale / self.num_samples as f32 } else { 0.0 };
        } else {
            kfilm_convert.scale = pass_info.scale;

            if !info.use_sample_count {
                kfilm_convert.pass_use_filter = 0;
            }
        }

        kfilm_convert.exposure = if pass_info.use_exposure { self.exposure } else { 1.0 };

        kfilm_convert.scale_exposure = kfilm_convert.scale * kfilm_convert.exposure;

        kfilm_convert.use_approximate_shadow_catcher = info.use_approximate_shadow_catcher as i32;
        kfilm_convert.use_approximate_shadow_catcher_background = info.use_approximate_shadow_catcher_background as i32;
        kfilm_convert.show_active_pixels = info.show_active_pixels as i32;

        kfilm_convert.num_components = num_components;
        kfilm_convert.pixel_stride = pixel_stride;

        kfilm_convert.is_denoised = (info.mode == PassMode::DENOISED) as i32;
        kfilm_convert
    }

    /// Both `run_get_pass_kernel_processor_float` and `run_get_pass_kernel_processor_half_rgba`.
    fn run_get_pass_kernel_processor(
        &self,
        render_buffers: &RenderBuffers,
        buffer_params: &BufferParams,
        destination: &mut Destination,
        num_components: i32,
        float: FloatFn,
        half_rgba: HalfRgbaFn,
    ) -> Result<(), PassError> {
        let pass_stride = buffer_params.pass_stride as usize;
        let buffer_row_stride = buffer_params.stride as usize * pass_stride;

        let window_data = &render_buffers.buffer
            [buffer_params.window_x as usize * pass_stride + buffer_params.window_y as usize * buffer_row_stride..];
        let window_width = buffer_params.window_width as usize;
        let window_height = buffer_params.window_height as usize;
        if window_width == 0 || window_height == 0 {
            return Ok(());
        }

        match destination {
            Destination::Float { pixels, offset, pixel_offset, pixel_stride, .. } => {
                let pixel_stride = if *pixel_stride != 0 { *pixel_stride } else { num_components as usize };
                let kfilm_convert = self.init_kernel_film_convert(buffer_params, num_components, pixel_stride as i32);
                let start = *pixel_offset + *offset * pixel_stride;
                /* The last pixel need not be followed by what lies between two pixels. */
                let length = (window_width * window_height - 1) * pixel_stride + num_components as usize;
                let pixels = pixels.get_mut(start..start + length).ok_or(PassError::TooSmall)?;
                self.rows(pixels, window_width * pixel_stride, |y, pixel| {
                    let buffer = &window_data[y * buffer_row_stride..];
                    float(
                        &kfilm_convert,
                        buffer,
                        pixel,
                        window_width as i32,
                        pass_stride as i32,
                        pixel_stride as i32,
                    );
                });
            }
            Destination::HalfRgba { pixels, offset, stride } => {
                let kfilm_convert = self.init_kernel_film_convert(buffer_params, num_components, num_components);
                let stride = if *stride != 0 { *stride } else { window_width };
                let length = (window_height - 1) * stride + window_width;
                let pixels = pixels.get_mut(*offset..*offset + length).ok_or(PassError::TooSmall)?;
                self.rows(pixels, stride, |y, pixel| {
                    let buffer = &window_data[y * buffer_row_stride..];
                    half_rgba(&kfilm_convert, buffer, pixel, window_width as i32, pass_stride as i32);
                });
            }
        }
        Ok(())
    }

    /// Every row in some thread.
    fn rows<T: Send>(&self, pixels: &mut [T], stride: usize, row: impl Fn(usize, &mut [T]) + Sync) {
        let rows = std::sync::Mutex::new(pixels.chunks_mut(stride).enumerate());
        let next = || rows.lock().unwrap().next();
        let work = || {
            while let Some((y, pixels)) = next() {
                row(y, pixels);
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..self.threads {
                scope.spawn(work);
            }
            work();
        });
    }

    /// Set pass data for the given render buffers.
    pub fn set_render_tile_pixels(
        &self,
        render_buffers: &mut RenderBuffers,
        pixels: &[f32],
        num_components: i32,
    ) -> Result<(), PassError> {
        let info = &self.pass_access_info;
        let pass_info = info.get_info();
        let params = &render_buffers.params;
        if info.offset == PASS_UNUSED || info.offset + pass_info.num_components > params.pass_stride {
            return Err(PassError::Missing(info.type_));
        }
        let size = params.width as usize * params.height as usize;
        let in_stride = num_components as usize;
        if pixels.len() < size * in_stride {
            return Err(PassError::TooSmall);
        }
        let num_components_to_copy = num_components.min(pass_info.num_components) as usize;

        let out_stride = params.pass_stride as usize;
        let offset = info.offset as usize;
        for (out, in_) in
            render_buffers.buffer.chunks_exact_mut(out_stride).zip(pixels.chunks_exact(in_stride)).take(size)
        {
            out[offset..offset + num_components_to_copy].copy_from_slice(&in_[..num_components_to_copy]);
        }
        Ok(())
    }
}

/// Whether some pixel has samples of a shadow catcher.
fn any_shadow_catcher(params: &BufferParams, buffer: &[f32]) -> bool {
    let offset = params.get_pass_offset(PASS_SHADOW_CATCHER_SAMPLE_COUNT, PassMode::NOISY) as usize;
    buffer.chunks_exact(params.pass_stride as usize).any(|pixel| pixel[offset] != 0.0)
}

/// When requesting a single channel pass as RGBA, or RGB pass as RGBA,
/// fill in the additional components for convenience.
///
/// Changed: the pixels of the window are filled, and they are `pixel_stride` apart as everywhere else. The original counts
/// the whole buffer and goes on by `num_components`, which is the same as long as nothing lies outside of the window and
/// between the pixels.
fn pad_pixels(buffer_params: &BufferParams, destination: &mut Destination, src_num_components: i32) {
    let width = buffer_params.window_width as usize;
    let height = buffer_params.window_height as usize;

    match destination {
        Destination::Float { pixels, num_components, offset, pixel_offset, pixel_stride } => {
            let dest_num_components = *num_components;
            if src_num_components >= dest_num_components {
                return;
            }
            let pixel_stride = if *pixel_stride != 0 { *pixel_stride } else { dest_num_components as usize };
            let start = *pixel_offset + pixel_stride * *offset;
            for pixel in pixels[start..].chunks_mut(pixel_stride).take(width * height) {
                if dest_num_components >= 3 && src_num_components == 1 {
                    pixel[1] = pixel[0];
                    pixel[2] = pixel[0];
                }
                if dest_num_components >= 4 {
                    pixel[3] = 1.0;
                }
            }
        }
        /* Nothing to fill: the pass is asked for as many numbers as it has. The kernel makes a single number grey and leaves
         * the alpha of a pass without one at 1. */
        Destination::HalfRgba { .. } => (),
    }
}
