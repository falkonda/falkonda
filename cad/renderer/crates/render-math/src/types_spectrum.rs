/* SPDX-FileCopyrightText: 2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_spectrum.h`.

use crate::types_float3::{Float3, PackedFloat3, make_float3, make_float3_f};

pub const SPECTRUM_CHANNELS: usize = 3;

pub type Spectrum = Float3;
pub type PackedSpectrum = PackedFloat3;

#[inline(always)]
pub const fn make_spectrum(f: f32) -> Spectrum {
    make_float3_f(f)
}

#[inline(always)]
pub const fn zero_spectrum() -> Spectrum {
    make_float3(0.0, 0.0, 0.0)
}

#[inline(always)]
pub const fn one_spectrum() -> Spectrum {
    make_float3(1.0, 1.0, 1.0)
}
