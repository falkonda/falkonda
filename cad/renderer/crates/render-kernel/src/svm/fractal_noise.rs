/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/fractal_noise.h`.
//!
//! The original has every function four times, for one to four dimensions. Here `NoiseInput` says which noise belongs to a
//! point.

use core::ops::{Add, Mul, MulAssign};

use render_math::*;

use crate::svm::noise::*;

/// A point the noise is evaluated at: `f32`, `Float2`, `Float3` or `Float4`.
pub trait NoiseInput: Copy + Mul<f32, Output = Self> + MulAssign<f32> + Add<Output = Self> {
    /// `snoise_1d` to `snoise_4d`
    fn snoise(self) -> f32;
}

macro_rules! noise_input {
    ($($T:ident $f:ident),+) => {$(
        impl NoiseInput for $T {
            #[inline(always)]
            fn snoise(self) -> f32 {
                $f(self)
            }
        }
    )+};
}
noise_input! { f32 snoise_1d, Float2 snoise_2d, Float3 snoise_3d, Float4 snoise_4d }

/* Fractal Brownian motion. */

pub fn noise_fbm<T: NoiseInput>(p: T, detail: f32, roughness: f32, lacunarity: f32, normalize: bool) -> f32 {
    let mut fscale = 1.0;
    let mut amp = 1.0;
    let mut maxamp = 0.0;
    let mut sum = 0.0;

    for _ in 0..=float_to_int(detail) {
        let t = (p * fscale).snoise();
        sum += t * amp;
        maxamp += amp;
        amp *= roughness;
        fscale *= lacunarity;
    }
    let rmd = detail - floorf(detail);
    if rmd != 0.0 {
        let t = (p * fscale).snoise();
        let sum2 = sum + t * amp;
        return if normalize {
            mix(0.5 * sum / maxamp + 0.5, 0.5 * sum2 / (maxamp + amp) + 0.5, rmd)
        } else {
            mix(sum, sum2, rmd)
        };
    }
    if normalize { 0.5 * sum / maxamp + 0.5 } else { sum }
}

/* Multifractal */

pub fn noise_multi_fractal<T: NoiseInput>(mut p: T, detail: f32, roughness: f32, lacunarity: f32) -> f32 {
    let mut value = 1.0;
    let mut pwr = 1.0;

    for _ in 0..=float_to_int(detail) {
        value *= pwr * p.snoise() + 1.0;
        pwr *= roughness;
        p *= lacunarity;
    }

    let rmd = detail - floorf(detail);
    if rmd != 0.0 {
        value *= rmd * pwr * p.snoise() + 1.0; /* correct? */
    }

    value
}

/* Heterogeneous Terrain */

pub fn noise_hetero_terrain<T: NoiseInput>(mut p: T, detail: f32, roughness: f32, lacunarity: f32, offset: f32) -> f32 {
    let mut pwr = roughness;

    /* first unscaled octave of function; later octaves are scaled */
    let mut value = offset + p.snoise();
    p *= lacunarity;

    for _ in 1..=float_to_int(detail) {
        let increment = (p.snoise() + offset) * pwr * value;
        value += increment;
        pwr *= roughness;
        p *= lacunarity;
    }

    let rmd = detail - floorf(detail);
    if rmd != 0.0 {
        let increment = (p.snoise() + offset) * pwr * value;
        value += rmd * increment;
    }

    value
}

/* Hybrid Additive/Multiplicative Multifractal Terrain */

pub fn noise_hybrid_multi_fractal<T: NoiseInput>(
    mut p: T,
    detail: f32,
    roughness: f32,
    lacunarity: f32,
    offset: f32,
    gain: f32,
) -> f32 {
    let mut pwr = 1.0;
    let mut value = 0.0;
    let mut weight = 1.0;

    let mut i = 0;
    while (weight > 0.001) && (i <= float_to_int(detail)) {
        weight = fminf(weight, 1.0);

        let signal = (p.snoise() + offset) * pwr;
        pwr *= roughness;
        value += weight * signal;
        weight *= gain * signal;
        p *= lacunarity;
        i += 1;
    }

    let rmd = detail - floorf(detail);
    if (rmd != 0.0) && (weight > 0.001) {
        weight = fminf(weight, 1.0);
        let signal = (p.snoise() + offset) * pwr;
        value += rmd * weight * signal;
    }

    value
}

/* Ridged Multifractal Terrain */

pub fn noise_ridged_multi_fractal<T: NoiseInput>(
    mut p: T,
    detail: f32,
    roughness: f32,
    lacunarity: f32,
    offset: f32,
    gain: f32,
) -> f32 {
    let mut pwr = roughness;

    let mut signal = offset - fabsf(p.snoise());
    signal *= signal;
    let mut value = signal;

    for _ in 1..=float_to_int(detail) {
        p *= lacunarity;
        let weight = saturatef(signal * gain);
        signal = offset - fabsf(p.snoise());
        signal *= signal;
        signal *= weight;
        value += signal * pwr;
        pwr *= roughness;
    }

    value
}
