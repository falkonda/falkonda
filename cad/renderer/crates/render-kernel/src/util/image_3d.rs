/* SPDX-FileCopyrightText: 2011-2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/util/image_3d.h`.
//!
//! Three-dimensional images are volume grids in NanoVDB format, which the port does not have. `support::unsupported`
//! refuses scenes with them before the render.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;
use crate::types_image::*;

pub fn kernel_image_interp_3d(
    kg: &KernelGlobals,
    _sd: &mut ShaderData,
    image_texture_id: i32,
    _P: Float3,
    _interp: InterpolationType,
    _stochastic: bool,
) -> Float4 {
    let tex = &kernel_data_fetch!(kg, image_textures, image_texture_id);
    let info = &kernel_data_fetch!(kg, image_info, tex.image_info_id);

    if is_nanovdb_type(info.data_type as i32) {
        panic!("volume grids in NanoVDB format are not supported: support::unsupported() refuses this scene");
    }

    IMAGE_MISSING_RGBA
}
