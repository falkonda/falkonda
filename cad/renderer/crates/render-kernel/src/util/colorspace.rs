/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/util/colorspace.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::tables::*;

pub fn xyz_to_rgb(kg: &KernelGlobals, xyz: Float3) -> Float3 {
    make_float3(
        dot(Float3::from(kg.data.film.xyz_to_r), xyz),
        dot(Float3::from(kg.data.film.xyz_to_g), xyz),
        dot(Float3::from(kg.data.film.xyz_to_b), xyz),
    )
}

pub fn xyz_to_rgb_clamped(kg: &KernelGlobals, xyz: Float3) -> Float3 {
    max(xyz_to_rgb(kg, xyz), zero_float3())
}

pub fn rec709_to_rgb(kg: &KernelGlobals, rec709: Float3) -> Float3 {
    if kg.data.film.is_rec709 != 0 {
        rec709
    } else {
        make_float3(
            dot(Float3::from(kg.data.film.rec709_to_r), rec709),
            dot(Float3::from(kg.data.film.rec709_to_g), rec709),
            dot(Float3::from(kg.data.film.rec709_to_b), rec709),
        )
    }
}

/// `c` is `Float3` or `Dual3`.
pub fn linear_rgb_to_gray<T: Dot<Float3>>(kg: &KernelGlobals, c: T) -> T::Output {
    dot(c, Float3::from(kg.data.film.rgb_to_y))
}

#[inline(always)]
pub fn rgb_to_spectrum(rgb: Float3) -> Spectrum {
    rgb
}

#[inline(always)]
pub fn spectrum_to_rgb(s: Spectrum) -> Float3 {
    s
}

pub fn spectrum_to_gray(kg: &KernelGlobals, c: Spectrum) -> f32 {
    linear_rgb_to_gray(kg, spectrum_to_rgb(c))
}

/// Given a wavelength, convert it to rgb in the working color space, assuming D65 illuminant.
/// [Metameric: Spectral Uplifting via Controllable Color Constraints]
/// (<https://markvanderuit.nl/files/2023-07-23-paper-metameric/metameric-paper.pdf>)
/// by Mark van de Ruit and Elmar Eisemann, Eq. (1).
pub fn wavelength_to_rgb_d65(kg: &KernelGlobals, lambda_um: f32) -> Float3 {
    let mut i = 0;
    let f = floorfrac((lambda_um - WAVELENGTH_CIE_MIN) / WAVELENGTH_DLAMBDA, &mut i);

    if i < 0 || i >= WAVELENGTH_RESOLUTION as i32 {
        return zero_float3();
    }

    let i = i as usize;
    let (c, next) = (&cie_color_match[i], &cie_color_match[i + 1]);
    let mut xyz = mix(make_float3(c[0], c[1], c[2]), make_float3(next[0], next[1], next[2]), f);
    xyz *= mix(cie_d65_spd[i], cie_d65_spd[i + 1], f);

    xyz_to_rgb(kg, xyz * CIE_D65_NORMALIZATION)
}

/// Importance sample a wavelength, in micrometers. Optionally output probability.
/// See `intern/cycles/app/cie_d65_luminance_fit.py` of the original for the fitting.
pub fn sample_wavelength(mut rand: f32, prob: Option<&mut f32>) -> f32 {
    const a: f32 = 21.71348444564851;
    const x0: f32 = 0.5554867905834258;
    const y0: f32 = 0.021659159132699574;
    const N: f32 = 0.9707633294863183;

    rand = N * rand + y0;

    if let Some(prob) = prob {
        /* The derivative of F(x) = 1/(1+e^-(a(x-x0))) is F'(x) = a * F(x) * (1 - F(x)). */
        *prob = a * rand * (1.0 - rand);
        /* Normalization */
        *prob *= (WAVELENGTH_CIE_MAX - WAVELENGTH_CIE_MIN) / N;
    }

    let wavelength = -fast_logf(1.0 / rand - 1.0) / a + x0;
    clamp(wavelength, WAVELENGTH_CIE_MIN, WAVELENGTH_CIE_MAX)
}
