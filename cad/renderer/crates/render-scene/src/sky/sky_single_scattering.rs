/* SPDX-FileCopyrightText: 2011-2020 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `sky_single_scattering.cpp`.

#![allow(non_snake_case, clippy::excessive_precision, clippy::approx_constant)]

use super::sky_math::*;
use crate::util::task::parallel_for_rows;

/* Constants. */
/// Rayleigh scale height (m).
const RAYLEIGH_SCALE: f32 = 8e3;
/// Mie scale height (m).
const MIE_SCALE: f32 = 1.2e3;
/// Mie scattering coefficient (m^-1).
const MIE_COEFF: f32 = 2e-5;
/// Aerosols anisotropy.
const MIE_G: f32 = 0.76;
/// Squared aerosols anisotropy.
const SQR_G: f32 = MIE_G * MIE_G;
/// Radius of Earth (m).
const EARTH_RADIUS: f32 = 6360e3;
/// Radius of atmosphere (m).
const ATMOSPHERE_RADIUS: f32 = 6420e3;
/// Segments of primary ray.
const STEPS: i32 = 32;
/// Number of wavelengths.
const NUM_WAVELENGTHS: usize = 21;
/// Lowest sampled wavelength (nm).
const MIN_WAVELENGTH: i32 = 380;
/// Highest sampled wavelength (nm).
const MAX_WAVELENGTH: i32 = 780;
/// Step between each sampled wavelength (nm).
const STEP_LAMBDA: f32 = ((MAX_WAVELENGTH - MIN_WAVELENGTH) / (NUM_WAVELENGTHS as i32 - 1)) as f32;
/// Sun irradiance on top of the atmosphere (W*m^-2*nm^-1).
const IRRADIANCE: [f32; NUM_WAVELENGTHS] = [
    1.45756829855592995315, 1.56596305559738380175, 1.65148449067670455293,
    1.71496242737209314555, 1.75797983805020541226, 1.78256407885924539336,
    1.79095108475838560302, 1.78541550133410664714, 1.76815554864306845317,
    1.74122069647250410362, 1.70647127164943679389, 1.66556087452739887134,
    1.61993437242451854274, 1.57083597368892080581, 1.51932335059305478886,
    1.46628494965214395407, 1.41245852740172450623, 1.35844961970384092709,
    1.30474913844739281998, 1.25174963272610817455, 1.19975998755420620867,
];
/// Rayleigh scattering coefficient (m^-1).
const RAYLEIGH_COEFF: [f32; NUM_WAVELENGTHS] = [
    0.00005424820087636473, 0.00004418549866505454, 0.00003635151910165377,
    0.00003017929012024763, 0.00002526320226989157, 0.00002130859310621843,
    0.00001809838025320633, 0.00001547057129129042, 0.00001330284977336850,
    0.00001150184784075764, 0.00000999557429990163, 0.00000872799973630707,
    0.00000765513700977967, 0.00000674217203751443, 0.00000596134125832052,
    0.00000529034598065810, 0.00000471115687557433, 0.00000420910481110487,
    0.00000377218381260133, 0.00000339051255477280, 0.00000305591531679811,
];
/// Ozone absorption coefficient (m^-1).
const OZONE_COEFF: [f32; NUM_WAVELENGTHS] = [
    0.00000000325126849861, 0.00000000585395365047, 0.00000001977191155085,
    0.00000007309568762914, 0.00000020084561514287, 0.00000040383958096161,
    0.00000063551335912363, 0.00000096707041180970, 0.00000154797400424410,
    0.00000209038647223331, 0.00000246128056164565, 0.00000273551299461512,
    0.00000215125863128643, 0.00000159051840791988, 0.00000112356197979857,
    0.00000073527551487574, 0.00000046450130357806, 0.00000033096079921048,
    0.00000022512612292678, 0.00000014879129266490, 0.00000016828623364192,
];
/// CIE XYZ color matching functions.
const CMF_XYZ: [[f32; 3]; NUM_WAVELENGTHS] = [
    [0.00136800000, 0.00003900000, 0.00645000100],
    [0.01431000000, 0.00039600000, 0.06785001000],
    [0.13438000000, 0.00400000000, 0.64560000000],
    [0.34828000000, 0.02300000000, 1.74706000000],
    [0.29080000000, 0.06000000000, 1.66920000000],
    [0.09564000000, 0.13902000000, 0.81295010000],
    [0.00490000000, 0.32300000000, 0.27200000000],
    [0.06327000000, 0.71000000000, 0.07824999000],
    [0.29040000000, 0.95400000000, 0.02030000000],
    [0.59450000000, 0.99500000000, 0.00390000000],
    [0.91630000000, 0.87000000000, 0.00165000100],
    [1.06220000000, 0.63100000000, 0.00080000000],
    [0.85444990000, 0.38100000000, 0.00019000000],
    [0.44790000000, 0.17500000000, 0.00002000000],
    [0.16490000000, 0.06100000000, 0.00000000000],
    [0.04677000000, 0.01700000000, 0.00000000000],
    [0.01135916000, 0.00410200000, 0.00000000000],
    [0.00289932700, 0.00104700000, 0.00000000000],
    [0.00069007860, 0.00024920000, 0.00000000000],
    [0.00016615050, 0.00006000000, 0.00000000000],
    [0.00004150994, 0.00001499000, 0.00000000000],
];

/* Parameters for optical depth quadrature.
 * See the comment in ray_optical_depth for more detail.
 * Computed using sympy and following Python code:
 * # from sympy.integrals.quadrature import gauss_laguerre
 * # from sympy import exp
 * # x, w = gauss_laguerre(8, 50)
 * # xend = 25
 * # print([(xi / xend).evalf(10) for xi in x])
 * # print([(wi * exp(xi) / xend).evalf(10) for xi, wi in zip(x, w)])
 */
const QUADRATURE_STEPS: usize = 8;
const QUADRATURE_NODES: [f32; QUADRATURE_STEPS] = [
    0.006811185292,
    0.03614807107,
    0.09004346519,
    0.1706680068,
    0.2818362161,
    0.4303406404,
    0.6296271457,
    0.9145252695,
];
const QUADRATURE_WEIGHTS: [f32; QUADRATURE_STEPS] = [
    0.01750893642,
    0.04135477391,
    0.06678839063,
    0.09507698807,
    0.1283416365,
    0.1707430204,
    0.2327233347,
    0.3562490486,
];

fn geographical_to_direction(lat: f32, lon: f32) -> float3 {
    make_float3(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
}

fn spec_to_xyz(spectrum: &[f32; NUM_WAVELENGTHS]) -> float3 {
    let mut xyz = make_float3(0.0, 0.0, 0.0);
    for i in 0..NUM_WAVELENGTHS {
        xyz.x += CMF_XYZ[i][0] * spectrum[i];
        xyz.y += CMF_XYZ[i][1] * spectrum[i];
        xyz.z += CMF_XYZ[i][2] * spectrum[i];
    }
    xyz * STEP_LAMBDA
}

/* Atmosphere volume models */
fn density_rayleigh(height: f32) -> f32 {
    (-height / RAYLEIGH_SCALE).exp()
}

fn density_mie(height: f32) -> f32 {
    (-height / MIE_SCALE).exp()
}

fn density_ozone(height: f32) -> f32 {
    (1.0 - ((height as f64 - 25000.0).abs() / 15000.0)).max(0.0) as f32
}

fn phase_rayleigh(mu: f32) -> f32 {
    (0.1875 * M_1_PI_F) * (1.0 + sqr(mu))
}

fn phase_mie(mu: f32) -> f32 {
    (3.0 * (1.0 - SQR_G) * (1.0 + sqr(mu)))
        / (8.0 * M_PI_F * (2.0 + SQR_G) * (1.0 + SQR_G - 2.0 * MIE_G * mu).powf(1.5))
}

/* Intersection helpers. */
fn surface_intersection(pos: float3, dir: float3) -> bool {
    if dir.z >= 0.0 {
        return false;
    }
    let b = -2.0 * dot(dir, -pos);
    let c = len_squared(pos) - sqr(EARTH_RADIUS);
    let t = b * b - 4.0 * c;
    t >= 0.0
}

fn atmosphere_intersection(pos: float3, dir: float3) -> float3 {
    let b = -2.0 * dot(dir, -pos);
    let c = len_squared(pos) - sqr(ATMOSPHERE_RADIUS);
    let t = (-b + (b * b - 4.0 * c).sqrt()) / 2.0;
    make_float3(pos.x + dir.x * t, pos.y + dir.y * t, pos.z + dir.z * t)
}

fn ray_optical_depth(ray_origin: float3, ray_dir: float3) -> float3 {
    /* This function computes the optical depth along a ray.
     * Instead of using classic ray marching, the code is based on Gauss-Laguerre quadrature,
     * which is designed to compute the integral of f(x)*exp(-x) from 0 to infinity.
     * This works well here, since the optical depth along the ray tends to decrease exponentially.
     * By setting f(x) = g(x) exp(x), the exponentials cancel out and we get the integral of g(x).
     * The nodes and weights used here are the standard n=6 Gauss-Laguerre values, except that
     * the exp(x) scaling factor is already included in the weights.
     * The parametrization along the ray is scaled so that the last quadrature node is still within
     * the atmosphere. */
    let ray_end = atmosphere_intersection(ray_origin, ray_dir);
    let ray_length = distance(ray_origin, ray_end);

    let segment = ray_length * ray_dir;

    /* Instead of tracking the transmission spectrum across all wavelengths directly,
     * we use the fact that the density always has the same spectrum for each type of
     * scattering, so we split the density into a constant spectrum and a factor and
     * only track the factors. */
    let mut optical_depth = make_float3(0.0, 0.0, 0.0);

    for i in 0..QUADRATURE_STEPS {
        let P = ray_origin + QUADRATURE_NODES[i] * segment;

        /* Height above sea level. */
        let height = len(P) - EARTH_RADIUS;

        let density = make_float3(density_rayleigh(height), density_mie(height), density_ozone(height));
        optical_depth += density * QUADRATURE_WEIGHTS[i];
    }

    optical_depth * ray_length
}

fn single_scattering(
    ray_dir: float3,
    sun_dir: float3,
    ray_origin: float3,
    air_density: f32,
    aerosol_density: f32,
    ozone_density: f32,
) -> [f32; NUM_WAVELENGTHS] {
    /* This code computes single-inscattering along a ray through the atmosphere. */
    let ray_end = atmosphere_intersection(ray_origin, ray_dir);
    let ray_length = distance(ray_origin, ray_end);

    /* To compute the inscattering, we step along the ray in segments and accumulate
     * the inscattering as well as the optical depth along each segment. */
    let segment_length = ray_length / STEPS as f32;
    let segment = segment_length * ray_dir;

    /* See ray_optical_depth. */
    let mut optical_depth = make_float3(0.0, 0.0, 0.0);

    /* Zero out light accumulation. */
    let mut r_spectrum = [0.0; NUM_WAVELENGTHS];

    /* Phase function for scattering and the density scale factor. */
    let mu = dot(ray_dir, sun_dir);
    let phase_function = make_float3(phase_rayleigh(mu), phase_mie(mu), 0.0);
    let density_scale = make_float3(air_density, aerosol_density, ozone_density);

    /* The density and in-scattering of each segment is evaluated at its middle. */
    let mut P = ray_origin + 0.5 * segment;

    for _ in 0..STEPS {
        /* Height above sea level. */
        let height = len(P) - EARTH_RADIUS;

        /* Evaluate and accumulate optical depth along the ray. */
        let density = density_scale * make_float3(density_rayleigh(height), density_mie(height), density_ozone(height));
        optical_depth += segment_length * density;

        /* If the Earth isn't in the way, evaluate inscattering from the Sun. */
        if !surface_intersection(P, sun_dir) {
            let light_optical_depth = density_scale * ray_optical_depth(P, sun_dir);
            let total_optical_depth = optical_depth + light_optical_depth;

            /* Attenuation of light. */
            for wl in 0..NUM_WAVELENGTHS {
                let extinction_density =
                    total_optical_depth * make_float3(RAYLEIGH_COEFF[wl], 1.11 * MIE_COEFF, OZONE_COEFF[wl]);
                let attenuation = (-reduce_add(extinction_density)).exp();

                let scattering_density = density * make_float3(RAYLEIGH_COEFF[wl], MIE_COEFF, 0.0);

                /* The total inscattered radiance from one segment is:
                 * Tr(A<->B) * Tr(B<->C) * sigma_s * phase * L * segment_length
                 *
                 * These terms are:
                 * Tr(A<->B): Transmission from start to scattering position (tracked in optical_depth)
                 * Tr(B<->C): Transmission from scattering position to light (computed in
                 * ray_optical_depth) sigma_s: Scattering density phase: Phase function of the scattering
                 * type (Rayleigh or Mie) L: Radiance coming from the light source segment_length: The
                 * length of the segment
                 *
                 * The code here is just that, with a bit of additional optimization to not store full
                 * spectra for the optical depth
                 */
                r_spectrum[wl] +=
                    attenuation * reduce_add(phase_function * scattering_density) * IRRADIANCE[wl] * segment_length;
            }
        }

        /* Advance along ray. */
        P += segment;
    }
    r_spectrum
}

/// `pixels` has `width * height` pixels of `stride` numbers, of which the first three are written. `height` is even.
#[allow(clippy::too_many_arguments)]
pub fn SKY_single_scattering_precompute_texture(
    pixels: &mut [f32],
    stride: usize,
    width: usize,
    height: usize,
    sun_elevation: f32,
    altitude: f32,
    air_density: f32,
    aerosol_density: f32,
    ozone_density: f32,
) {
    /* Clamp altitude to avoid numerical issues. */
    let altitude = clamp(altitude, 1.0, 59999.0);
    /* Calculate texture pixels. */
    let half_width = width / 2;
    let half_height = height / 2;
    let cam_pos = make_float3(0.0, 0.0, EARTH_RADIUS + altitude);
    let sun_dir = geographical_to_direction(sun_elevation, 0.0);
    let longitude_step = M_2PI_F / width as f32;
    let rows_per_task = (1024 / width).max(1);
    let (lower, upper) = pixels.split_at_mut(half_height * width * stride);

    /* Compute Sky in the upper hemisphere. */
    parallel_for_rows(upper, width * stride, rows_per_task, |row, pixel_row| {
        let y = half_height + row;
        /* Sample more pixels toward the horizon. */
        let latitude = M_PI_2_F * sqr(y as f32 / half_height as f32 - 1.0);

        for x in 0..half_width {
            let longitude = longitude_step * x as f32 - M_PI_F;
            let dir = geographical_to_direction(latitude, longitude);
            let spectrum = single_scattering(dir, sun_dir, cam_pos, air_density, aerosol_density, ozone_density);
            let xyz = spec_to_xyz(&spectrum);

            /* Store pixels, and mirror sky. */
            for pos_x in [x * stride, (width - x - 1) * stride] {
                pixel_row[pos_x..pos_x + 3].copy_from_slice(&[xyz.x, xyz.y, xyz.z]);
            }
        }
    });

    /* Fill in the lower hemisphere by fading out the horizon. */
    let horizon_row = &upper[..width * stride];
    for (y, pixel_row) in lower.chunks_exact_mut(width * stride).enumerate() {
        /* Sample more pixels toward the horizon. */
        let latitude = M_PI_2_F * sqr(y as f32 / half_height as f32 - 1.0);
        let dir = geographical_to_direction(latitude, 0.0);
        let mut fade = 0.0;
        if dir.z < 0.4 {
            fade = 1.0 - dir.z * 2.5;
            fade = sqr(fade) * fade;
        }

        for (pixel, horizon) in pixel_row.chunks_exact_mut(stride).zip(horizon_row.chunks_exact(stride)) {
            for channel in 0..3 {
                pixel[channel] = horizon[channel] * fade;
            }
        }
    }
}

/*********** Sun ***********/
fn sun_radiation(
    cam_dir: float3,
    altitude: f32,
    air_density: f32,
    aerosol_density: f32,
    solid_angle: f32,
) -> [f32; NUM_WAVELENGTHS] {
    let cam_pos = make_float3(0.0, 0.0, EARTH_RADIUS + altitude);
    let optical_depth = ray_optical_depth(cam_pos, cam_dir);

    /* Compute final spectrum. */
    std::array::from_fn(|i| {
        /* Combine spectra and the optical depth into transmittance. */
        let transmittance = RAYLEIGH_COEFF[i] * optical_depth.x * air_density
            + 1.11 * MIE_COEFF * optical_depth.y * aerosol_density;
        IRRADIANCE[i] * (-transmittance).exp() / solid_angle
    })
}

/// The colours of the lowest and of the highest point of the sun's disc.
pub fn SKY_single_scattering_precompute_sun(
    sun_elevation: f32,
    angular_diameter: f32,
    altitude: f32,
    air_density: f32,
    aerosol_density: f32,
) -> ([f32; 3], [f32; 3]) {
    /* Clamp altitude to avoid numerical issues. */
    let altitude = clamp(altitude, 1.0, 59999.0);
    let half_angular = angular_diameter / 2.0;
    let solid_angle = M_2PI_F * (1.0 - half_angular.cos());
    let bottom = sun_elevation - half_angular;
    let top = sun_elevation + half_angular;

    /* Compute 2 pixels for Sun disc: one is the lowest point of the disc, one is the highest.
     * Return black pixels if Sun is below horizon. */
    let elevation_bottom = if bottom > 0.0 { bottom } else { 0.0 };
    let elevation_top = if top > 0.0 { top } else { 0.0 };
    if elevation_top <= 0.0 {
        return ([0.0; 3], [0.0; 3]);
    }
    let pixel = |elevation: f32| {
        let sun_dir = geographical_to_direction(elevation, 0.0);
        let pix = spec_to_xyz(&sun_radiation(sun_dir, altitude, air_density, aerosol_density, solid_angle));
        [pix.x, pix.y, pix.z]
    };
    (pixel(elevation_bottom), pixel(elevation_top))
}
