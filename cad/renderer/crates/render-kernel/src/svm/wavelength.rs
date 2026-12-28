/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/wavelength.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::svm::math_util::*;
use crate::svm::node_types::*;
use crate::svm::util::*;
use crate::util::colorspace::*;

/* Wavelength to RGB */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_wavelength(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeWavelength) {
    let lambda_nm: f32 = stack_load(stack, node.wavelength);
    let mut color = svm_math_wavelength_color_xyz(lambda_nm);
    color = xyz_to_rgb(kg, color);
    color *= 1.0 / 2.52; // Empirical scale from lg to make all comps <= 1

    /* Clamp to zero if values are smaller */
    color = max(color, make_float3(0.0, 0.0, 0.0));

    stack_store_float3(stack, node.color_offset, color);
}
