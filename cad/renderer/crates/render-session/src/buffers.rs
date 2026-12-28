/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `session/buffers.h` and `session/buffers.cpp`: the render buffer and where the passes are in it.

use render_kernel::types::*;
use render_scene::pass::*;

/// A pass in the render buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferPass {
    pub type_: PassType,
    pub mode: PassMode,
    pub name: String,
    pub include_albedo: bool,
    pub lightgroup: String,
    /// Where the pass begins in a pixel, or `PASS_UNUSED` if it is not stored but made from others when it is read.
    pub offset: i32,
}

impl Default for BufferPass {
    fn default() -> Self {
        BufferPass {
            type_: PASS_NONE,
            mode: PassMode::NOISY,
            name: String::new(),
            include_albedo: false,
            lightgroup: String::new(),
            offset: -1,
        }
    }
}

impl BufferPass {
    pub fn get_info(&self) -> PassInfo {
        PassInfo::new(self.type_, self.mode, self.include_albedo, !self.lightgroup.is_empty())
    }
}

/// Multiplied by 2 to be able to store noisy and denoised pass types.
const NUM_PASS_OFFSETS: usize = PASS_NUM as usize * 2;

/// Convert part information to an index of `BufferParams::pass_offset_`.
fn pass_type_mode_to_index(pass_type: PassType, mode: PassMode) -> usize {
    pass_type as usize * 2 + (mode == PassMode::DENOISED) as usize
}

/// Buffer Parameters
/// Size of render buffer and how it fits in the full image (border render).
#[derive(Clone, Debug, PartialEq)]
pub struct BufferParams {
    /// Width/height of the physical buffer.
    pub width: i32,
    pub height: i32,

    /// Windows defines which part of the buffers is visible. The part outside of the window is
    /// considered an `overscan`.
    ///
    /// Window X and Y are relative to the position of the buffer in the full buffer.
    pub window_x: i32,
    pub window_y: i32,
    pub window_width: i32,
    pub window_height: i32,

    /// Offset into and width/height of the full buffer.
    pub full_x: i32,
    pub full_y: i32,
    pub full_width: i32,
    pub full_height: i32,

    /// Runtime fields, only valid after `update_passes()` or `update_offset_stride()`.
    pub offset: i32,
    pub stride: i32,

    /// Runtime fields, only valid after `update_passes()`.
    pub pass_stride: i32,

    /// Properties which are used for accessing buffer pixels outside of scene graph.
    pub passes: Vec<BufferPass>,
    pub samples: i32,
    pub exposure: f32,
    pub use_approximate_shadow_catcher: bool,
    pub use_transparent_background: bool,

    /// Indexed by an index derived from pass type and mode, indicates offset of the corresponding
    /// pass in the buffer.
    /// If there are multiple passes with same type and mode contains lowest offset of all of them.
    pass_offset_: [i32; NUM_PASS_OFFSETS],
}

impl Default for BufferParams {
    fn default() -> Self {
        BufferParams {
            width: 0,
            height: 0,
            window_x: 0,
            window_y: 0,
            window_width: 0,
            window_height: 0,
            full_x: 0,
            full_y: 0,
            full_width: 0,
            full_height: 0,
            offset: -1,
            stride: -1,
            pass_stride: -1,
            passes: Vec::new(),
            samples: 0,
            exposure: 1.0,
            use_approximate_shadow_catcher: false,
            use_transparent_background: false,
            pass_offset_: [PASS_UNUSED; NUM_PASS_OFFSETS],
        }
    }
}

impl BufferParams {
    /// A picture that is rendered whole.
    pub fn whole(width: i32, height: i32) -> Self {
        let mut params = BufferParams {
            width,
            height,
            window_width: width,
            window_height: height,
            full_width: width,
            full_height: height,
            ..Default::default()
        };
        params.update_offset_stride();
        params
    }

    /// Pre-calculate all fields which depends on the passes.
    /// Updates offsets and strides which are stored outside of the passes.
    pub fn update_passes(&mut self) {
        self.update_offset_stride();
        self.pass_offset_ = [PASS_UNUSED; NUM_PASS_OFFSETS];

        self.pass_stride = 0;
        for pass in &self.passes {
            if pass.offset != PASS_UNUSED {
                let index = pass_type_mode_to_index(pass.type_, pass.mode);
                if self.pass_offset_[index] == PASS_UNUSED {
                    self.pass_offset_[index] = self.pass_stride;
                }

                self.pass_stride += pass.get_info().num_components;
            }
        }
    }

    /// `update_passes(scene_passes)`: takes the passes of the scene, gives each its place, and does the above. A pass
    /// that is only made from others has no place.
    pub fn set_passes(&mut self, scene_passes: impl IntoIterator<Item = BufferPass>) {
        self.passes.clear();

        let mut pass_stride = 0;
        for mut pass in scene_passes {
            let info = pass.get_info();
            if info.is_written {
                pass.offset = pass_stride;
                pass_stride += info.num_components;
            } else {
                pass.offset = PASS_UNUSED;
            }
            self.passes.push(pass);
        }

        self.update_passes();
    }

    /// Returns PASS_UNUSED if there is no such pass in the buffer.
    pub fn get_pass_offset(&self, pass_type: PassType, mode: PassMode) -> i32 {
        if pass_type == PASS_NONE {
            return PASS_UNUSED;
        }
        self.pass_offset_[pass_type_mode_to_index(pass_type, mode)]
    }

    pub fn find_pass_by_name(&self, name: &str) -> Option<&BufferPass> {
        self.passes.iter().find(|pass| pass.name == name)
    }

    pub fn find_pass(&self, type_: PassType, mode: PassMode) -> Option<&BufferPass> {
        self.passes.iter().find(|pass| pass.type_ == type_ && pass.mode == mode)
    }

    /// Get display pass from its name.
    /// Will do special logic to replace combined pass with shadow catcher matte.
    pub fn get_actual_display_pass<'a>(&'a self, pass: Option<&'a BufferPass>) -> Option<&'a BufferPass> {
        let pass = pass?;
        if pass.type_ == PASS_COMBINED && pass.lightgroup.is_empty() {
            if let Some(matte) = self.find_pass(PASS_SHADOW_CATCHER_MATTE, pass.mode) {
                return Some(matte);
            }
        }
        Some(pass)
    }

    pub fn update_offset_stride(&mut self) {
        self.offset = -(self.full_x + self.full_y * self.width);
        self.stride = self.width;
    }

    /// Whether the buffer has to be made again. The number of samples does not count.
    pub fn modified(&self, other: &BufferParams) -> bool {
        let other = BufferParams { samples: self.samples, ..other.clone() };
        *self != other
    }
}

/// Render Buffers
#[derive(Clone, Debug, Default)]
pub struct RenderBuffers {
    /// buffer parameters
    pub params: BufferParams,
    /// float buffer
    pub buffer: Vec<f32>,
}

impl RenderBuffers {
    pub fn reset(&mut self, params: &BufferParams) {
        debug_assert!(params.pass_stride != -1);
        self.params = params.clone();

        /* re-allocate buffer */
        let size = params.width as usize * params.pass_stride as usize * params.height as usize;
        self.buffer.clear();
        self.buffer.resize(size, 0.0);
    }

    pub fn zero(&mut self) {
        self.buffer.fill(0.0);
    }
}

/// Copy denoised passes form source to destination.
///
/// Buffer parameters are provided explicitly, allowing to copy pixels between render buffers which
/// content corresponds to a render result at a non-unit resolution divider.
///
/// `src_offset` allows to offset source pixel index which is used when a fraction of the source
/// buffer is to be copied.
///
/// Copy happens of the number of pixels in the destination.
pub fn render_buffers_host_copy_denoised(
    dst: &mut RenderBuffers,
    dst_params: &BufferParams,
    src: &RenderBuffers,
    src_params: &BufferParams,
    src_offset: usize,
) {
    debug_assert_eq!(dst_params.width, src_params.width);

    /* Create a map of pass offsets to be copied.
     * Assume offsets are different to allow copying passes between buffers with different set of
     * passes. */
    let mut pass_offsets = Vec::new();
    for pass_type in 0..PASS_NUM {
        let dst_offset = dst_params.get_pass_offset(pass_type, PassMode::DENOISED);
        let src_offset = src_params.get_pass_offset(pass_type, PassMode::DENOISED);
        if dst_offset == PASS_UNUSED || src_offset == PASS_UNUSED {
            continue;
        }
        /* Changed: a pass of a light group is smaller than the pass of the same type, the original copies too much then. */
        let components = |params: &BufferParams| {
            params.find_pass(pass_type, PassMode::DENOISED).map_or(0, |pass| pass.get_info().num_components)
        };
        let num_components = components(dst_params).min(components(src_params));
        pass_offsets.push((dst_offset as usize, src_offset as usize, num_components as usize));
    }

    /* Copy passes. */
    let dst_num_pixels = dst_params.width as usize * dst_params.height as usize;
    let dst_pixels = dst.buffer.chunks_exact_mut(dst_params.pass_stride as usize);
    let src_pixels = src.buffer.chunks_exact(src_params.pass_stride as usize).skip(src_offset);
    for (dst_pixel, src_pixel) in dst_pixels.zip(src_pixels).take(dst_num_pixels) {
        for &(dst_offset, src_offset, num_components) in &pass_offsets {
            dst_pixel[dst_offset..dst_offset + num_components]
                .copy_from_slice(&src_pixel[src_offset..src_offset + num_components]);
        }
    }
}
