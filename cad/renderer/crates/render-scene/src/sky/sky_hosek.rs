/* SPDX-FileCopyrightText: 2012-2013 Lukas Hosek and Alexander Wilkie. All rights reserved.
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Changed: ported to Rust. */

//! Port of `sky_hosek.cpp`, a sample implementation of the analytical skylight model presented in the SIGGRAPH 2012 paper
//! "An Analytic Model for Full Spectral Sky-Dome Radiance" by Lukas Hosek and Alexander Wilkie, Charles University in
//! Prague, version 1.4a, February 22nd, 2013. <http://cgg.mff.cuni.cz/projects/SkylightModelling/>
//!
//! Only the XYZ version that the sky texture uses: three channels, no wavelengths, no solar disc.

#![allow(non_snake_case)]

use super::sky_hosek_data::{DATASETS_XYZ, DATASETS_XYZ_RAD};
use std::f64::consts::PI as MATH_PI;

pub type SKY_ArHosekSkyModelConfiguration = [f64; 9];

/// The fields of the original's state that somebody reads, for the channels X, Y, Z.
#[derive(Clone, Copy, Debug, Default)]
#[allow(non_camel_case_types)]
pub struct SKY_ArHosekSkyModelState {
    pub configs: [SKY_ArHosekSkyModelConfiguration; 3],
    pub radiances: [f64; 3],
}

/// The quintic Bezier curve over the elevation: `matrix` holds six rows of `STEP` values, `i` is the column.
fn elevation_curve<const STEP: usize>(matrix: &[f64], i: usize, solar_elevation: f64) -> f64 {
    let elev = |k: usize| matrix[i + k * STEP];
    /* The compiler turns pow(x, 2.0) into a product in the original too. */
    let square = |x: f64| x * x;
    let rest = 1.0 - solar_elevation;
    rest.powf(5.0) * elev(0)
        + 5.0 * rest.powf(4.0) * solar_elevation * elev(1)
        + 10.0 * rest.powf(3.0) * square(solar_elevation) * elev(2)
        + 10.0 * square(rest) * solar_elevation.powf(3.0) * elev(3)
        + 5.0 * rest * solar_elevation.powf(4.0) * elev(4)
        + solar_elevation.powf(5.0) * elev(5)
}

fn ArHosekSkyModel_CookConfiguration(
    dataset: &[f64],
    config: &mut SKY_ArHosekSkyModelConfiguration,
    turbidity: f64,
    albedo: f64,
    solar_elevation: f64,
) {
    let int_turbidity = turbidity as i32;
    let turbidity_rem = turbidity - int_turbidity as f64;
    let solar_elevation = (solar_elevation / (MATH_PI / 2.0)).powf(1.0 / 3.0);
    let int_turbidity = int_turbidity as usize;

    // alb 0 low turb
    let elev_matrix = &dataset[9 * 6 * (int_turbidity - 1)..];
    for i in 0..9 {
        config[i] =
            (1.0 - albedo) * (1.0 - turbidity_rem) * elevation_curve::<9>(elev_matrix, i, solar_elevation);
    }

    // alb 1 low turb
    let elev_matrix = &dataset[9 * 6 * 10 + 9 * 6 * (int_turbidity - 1)..];
    for i in 0..9 {
        config[i] += albedo * (1.0 - turbidity_rem) * elevation_curve::<9>(elev_matrix, i, solar_elevation);
    }

    if int_turbidity == 10 {
        return;
    }

    // alb 0 high turb
    let elev_matrix = &dataset[9 * 6 * int_turbidity..];
    for i in 0..9 {
        config[i] += (1.0 - albedo) * turbidity_rem * elevation_curve::<9>(elev_matrix, i, solar_elevation);
    }

    // alb 1 high turb
    let elev_matrix = &dataset[9 * 6 * 10 + 9 * 6 * int_turbidity..];
    for i in 0..9 {
        config[i] += albedo * turbidity_rem * elevation_curve::<9>(elev_matrix, i, solar_elevation);
    }
}

fn ArHosekSkyModel_CookRadianceConfiguration(dataset: &[f64], turbidity: f64, albedo: f64, solar_elevation: f64) -> f64 {
    let int_turbidity = turbidity as i32;
    let turbidity_rem = turbidity - int_turbidity as f64;
    let solar_elevation = (solar_elevation / (MATH_PI / 2.0)).powf(1.0 / 3.0);
    let int_turbidity = int_turbidity as usize;

    // alb 0 low turb
    let elev_matrix = &dataset[6 * (int_turbidity - 1)..];
    let mut res = (1.0 - albedo) * (1.0 - turbidity_rem) * elevation_curve::<1>(elev_matrix, 0, solar_elevation);

    // alb 1 low turb
    let elev_matrix = &dataset[6 * 10 + 6 * (int_turbidity - 1)..];
    res += albedo * (1.0 - turbidity_rem) * elevation_curve::<1>(elev_matrix, 0, solar_elevation);

    if int_turbidity == 10 {
        return res;
    }

    // alb 0 high turb
    let elev_matrix = &dataset[6 * int_turbidity..];
    res += (1.0 - albedo) * turbidity_rem * elevation_curve::<1>(elev_matrix, 0, solar_elevation);

    // alb 1 high turb
    let elev_matrix = &dataset[6 * 10 + 6 * int_turbidity..];
    res += albedo * turbidity_rem * elevation_curve::<1>(elev_matrix, 0, solar_elevation);
    res
}

/// `turbidity` from 1 to 10 (the original reads outside of its tables otherwise), `elevation` in radians from 0 to pi/2.
pub fn SKY_arhosek_xyz_skymodelstate_alloc_init(turbidity: f64, albedo: f64, elevation: f64) -> SKY_ArHosekSkyModelState {
    let mut state = SKY_ArHosekSkyModelState::default();
    for channel in 0..3 {
        ArHosekSkyModel_CookConfiguration(
            DATASETS_XYZ[channel],
            &mut state.configs[channel],
            turbidity,
            albedo,
            elevation,
        );
        state.radiances[channel] =
            ArHosekSkyModel_CookRadianceConfiguration(DATASETS_XYZ_RAD[channel], turbidity, albedo, elevation);
    }
    state
}
