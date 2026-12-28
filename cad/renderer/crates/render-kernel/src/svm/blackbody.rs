/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/blackbody.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::svm::math_util::*;
use crate::svm::node_types::*;
use crate::svm::util::*;
use crate::util::colorspace::*;

/* Blackbody Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_blackbody(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeBlackbody) {
    /* Input */
    let temperature: f32 = stack_load(stack, node.temperature);

    let mut color_rgb = rec709_to_rgb(kg, svm_math_blackbody_color_rec709(temperature));
    color_rgb = max(color_rgb, zero_float3());

    stack_store_float3(stack, node.color_offset, color_rgb);
}
