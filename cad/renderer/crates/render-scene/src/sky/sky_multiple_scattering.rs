/* SPDX-FileCopyrightText: 2022 Fernando García Liñán
 * SPDX-FileCopyrightText: 2011-2025 Blender Authors
 *
 * SPDX-License-Identifier: MIT
 *
 * Changed: ported to Rust. */

//! Port of `sky_multiple_scattering.cpp`.
//!
//! That code is a converted version of the ShaderToy written by Fernando García Liñán.
//!
//! This shader is the final result of my Master's Thesis.
//! The main contributions are:
//!
//! 1. A spectral rendering technique that only requires 4 wavelength samples to
//!    get accurate results.
//! 2. A multiple scattering approximation.
//!
//! Both of these approximations rely on an analytical fit, so they only work for
//! Earth's atmosphere. We make up for it by using a very flexible atmosphere
//! model that is able to represent a wide variety of atmospheric conditions.
//!
//! A brief description of this spectral rendering technique can be found in the
//! following article:
//! <https://fgarlin.com/posts/2024-12-06-spectral_sky/>
//!
//! The path tracer that has been used as a ground truth can be found at:
//! <https://github.com/fgarlin/skytracer>

#![allow(non_snake_case, clippy::excessive_precision, clippy::approx_constant)]

use super::sky_math::*;
use crate::util::task::parallel_for_rows;

/* Earth's atmosphere parameters. */
/// Ground reflectance.
const GROUND_ALBEDO: float4 = make_float4(0.3, 0.3, 0.3, 0.3);
const PHASE_ISOTROPIC: f32 = M_1_4PI_F;
const RAYLEIGH_PHASE_SCALE: f32 = (3.0 / 16.0) * M_1_PI_F;
/// Aerosols anisotropy.
const G: f32 = 0.8;
const SQR_G: f32 = G * G;
/// Earth radius (km).
const EARTH_RADIUS: f32 = 6371.0;
/// Atmosphere thickness (km).
const ATMOSPHERE_THICKNESS: f32 = 100.0;
const ATMOSPHERE_RADIUS: f32 = EARTH_RADIUS + ATMOSPHERE_THICKNESS;
/* Ray marching steps. Higher steps means increased accuracy but worse performance. */
const TRANSMITTANCE_STEPS: i32 = 64;
const IN_SCATTERING_STEPS: i32 = 64;

/* LUTs. */
const TRANSMITTANCE_RES_X: usize = 256;
const TRANSMITTANCE_RES_Y: usize = 64;

/* Spectral data sampled at 630, 560, 490, 430 nm for urban area. */
const SUN_SPECTRAL_IRRADIANCE: float4 = make_float4(1.679, 1.828, 1.986, 1.307);
const MOLECULAR_SCATTERING_COEFFICIENT_BASE: float4 = make_float4(6.605e-3, 1.067e-2, 1.842e-2, 3.156e-2);
const OZONE_ABSORPTION_CROSS_SECTION: float4 = make_float4(3.472e-25, 3.914e-25, 1.349e-25, 11.03e-27);
/// Average ozone dobson of monthly mean values.
const OZONE_MEAN_DOBSON: f32 = 334.5;
const AEROSOL_ABSORPTION_CROSS_SECTION: float4 = make_float4(2.8722e-24, 4.6168e-24, 7.9706e-24, 1.3578e-23);
const AEROSOL_SCATTERING_CROSS_SECTION: float4 = make_float4(1.5908e-22, 1.7711e-22, 2.0942e-22, 2.4033e-22);
const AEROSOL_BASE_DENSITY: f32 = 1.3681e20;
const AEROSOL_BACKGROUND_DENSITY: f32 = 2e6;
const AEROSOL_HEIGHT_SCALE: f32 = 0.73;
/// Spectral to XYZ space conversion matrix.
const SPECTRAL_XYZ: [float3; 4] = [
    make_float3(53.386917738564668023, 22.981337506691024754, 0.0),
    make_float3(43.904844466369358263, 71.347795700053393866, 0.102506867965741307),
    make_float3(1.6137278251608962005, 18.422960591455485011, 31.742921188390805758),
    make_float3(20.762668673810577145, 2.3614213523314368527, 110.48009643252140334),
];

#[inline]
fn molecular_phase_function(cos_theta: f32) -> f32 {
    RAYLEIGH_PHASE_SCALE * (1.0 + sqr(cos_theta))
}

#[inline]
fn aerosol_phase_function(cos_theta: f32) -> f32 {
    let den = 1.0 + SQR_G + 2.0 * G * cos_theta;
    M_1_4PI_F * (1.0 - SQR_G) / (den * den.sqrt())
}

#[inline]
fn get_molecular_scattering_coefficient(h: f32) -> float4 {
    MOLECULAR_SCATTERING_COEFFICIENT_BASE * (-0.07771971 * h.powf(1.16364243)).exp()
}

#[inline]
fn get_molecular_absorption_coefficient(h: f32) -> float4 {
    let log_h = h.max(1e-4).ln();
    let density = 3.78547397e20 * (-sqr(log_h - 3.22261) * 5.55555555 - log_h).exp();
    OZONE_ABSORPTION_CROSS_SECTION * OZONE_MEAN_DOBSON * density
}

#[inline]
fn get_aerosol_density(h: f32) -> f32 {
    let division = AEROSOL_BACKGROUND_DENSITY / AEROSOL_BASE_DENSITY;
    AEROSOL_BASE_DENSITY * ((-h / AEROSOL_HEIGHT_SCALE).exp() + division)
}

#[inline]
fn spectral_to_xyz(L: float4) -> float3 {
    let mut xyz = make_float3(0.0, 0.0, 0.0);
    for (column, l) in SPECTRAL_XYZ.into_iter().zip(L.lanes()) {
        xyz += column * l;
    }
    xyz
}

/// Precomputed data.
struct SkyMultipleScattering {
    /// Rows of `TRANSMITTANCE_RES_X`, as float4; empty until `precompute_lut`.
    transmittance_lut: Vec<f32>,
    air_density: f32,
    aerosol_density: f32,
    ozone_density: f32,
}

impl SkyMultipleScattering {
    fn new(air_density: f32, aerosol_density: f32, ozone_density: f32) -> Self {
        SkyMultipleScattering { transmittance_lut: Vec::new(), air_density, aerosol_density, ozone_density }
    }

    /// Compute atmosphere's transmittance from the given altitude to the sun.
    fn get_transmittance(&self, cos_theta: f32, normalized_altitude: f32) -> float4 {
        let sun_dir = sun_direction(cos_theta);
        let distance_to_earth_center = mix(EARTH_RADIUS, ATMOSPHERE_RADIUS, normalized_altitude);
        let ray_origin = make_float3(0.0, 0.0, distance_to_earth_center);
        let t_d = ray_sphere_intersection(ray_origin, sun_dir, ATMOSPHERE_RADIUS);
        let t_step = t_d / TRANSMITTANCE_STEPS as f32;

        let mut result = make_float4(0.0, 0.0, 0.0, 0.0);
        for step in 0..TRANSMITTANCE_STEPS {
            let t = (step as f32 + 0.5) * t_step;
            let x_t = ray_origin + sun_dir * t;
            let altitude = (len(x_t) - EARTH_RADIUS).max(0.0);
            let [aerosol_absorption, aerosol_scattering, molecular_absorption, molecular_scattering] =
                self.get_atmosphere_collision_coefficients(altitude);
            let extinction = aerosol_absorption + aerosol_scattering + molecular_absorption + molecular_scattering;
            result += extinction * t_step;
        }

        exp4(-result)
    }

    /// Compute in-scattered radiance for the given ray.
    fn get_inscattering(&self, sun_dir: float3, ray_origin: float3, ray_dir: float3, t_d: f32) -> float4 {
        let cos_theta = dot(-ray_dir, sun_dir);
        let molecular_phase = molecular_phase_function(cos_theta);
        let aerosol_phase = aerosol_phase_function(cos_theta);
        let dt = t_d / IN_SCATTERING_STEPS as f32;
        let mut L_inscattering = make_float4(0.0, 0.0, 0.0, 0.0);
        let mut transmittance = make_float4(1.0, 1.0, 1.0, 1.0);
        for i in 0..IN_SCATTERING_STEPS {
            let t = (i as f32 + 0.5) * dt;
            let x_t = ray_origin + ray_dir * t;
            let distance_to_earth_center = len(x_t);
            let zenith_dir = x_t / distance_to_earth_center;
            let altitude = (distance_to_earth_center - EARTH_RADIUS).max(0.0);
            let normalized_altitude = altitude / ATMOSPHERE_THICKNESS;
            let sample_cos_theta = dot(zenith_dir, sun_dir);
            let [aerosol_absorption, aerosol_scattering, molecular_absorption, molecular_scattering] =
                self.get_atmosphere_collision_coefficients(altitude);
            let extinction = aerosol_absorption + aerosol_scattering + molecular_absorption + molecular_scattering;
            let transmittance_to_sun = self.lookup_transmittance(sample_cos_theta, normalized_altitude);
            let ms = self.lookup_multiscattering(sample_cos_theta, normalized_altitude, distance_to_earth_center);
            let S = SUN_SPECTRAL_IRRADIANCE
                * (molecular_scattering * (molecular_phase * transmittance_to_sun + ms)
                    + aerosol_scattering * (aerosol_phase * transmittance_to_sun + ms));
            let step_transmittance = exp4(-dt * extinction);
            /* Energy-conserving analytical integration "Physically Based Sky, Atmosphere and Cloud
             * Rendering in Frostbite" by Sébastien Hillaire. */
            let cut_ext = max4(extinction, 1e-7);
            let S_int = (S - S * step_transmittance) / cut_ext;
            L_inscattering = L_inscattering + transmittance * S_int;
            transmittance *= step_transmittance;
        }

        L_inscattering
    }

    /// Precompute the transmittance LUT. Must be called before get_inscattering().
    fn precompute_lut(&mut self) {
        let mut lut = vec![0.0; TRANSMITTANCE_RES_X * TRANSMITTANCE_RES_Y * 4];
        parallel_for_rows(&mut lut, TRANSMITTANCE_RES_X * 4, 4, |y, row| {
            for (x, entry) in row.chunks_exact_mut(4).enumerate() {
                let uv_x = x as f32 / (TRANSMITTANCE_RES_X - 1) as f32;
                let uv_y = y as f32 / (TRANSMITTANCE_RES_Y - 1) as f32;
                entry.copy_from_slice(&self.get_transmittance(uv_x * 2.0 - 1.0, uv_y).lanes());
            }
        });
        self.transmittance_lut = lut;
    }

    #[inline(always)]
    fn lut(&self, y: usize, x: usize) -> float4 {
        let at = (y * TRANSMITTANCE_RES_X + x) * 4;
        let l = &self.transmittance_lut[at..at + 4];
        make_float4(l[0], l[1], l[2], l[3])
    }

    /// Compute absorption/scattering coeffients at the given altitude: aerosol absorption and scattering, molecular
    /// absorption and scattering.
    #[inline]
    fn get_atmosphere_collision_coefficients(&self, altitude: f32) -> [float4; 4] {
        let local_aerosol_density = get_aerosol_density(altitude) * self.aerosol_density;
        [
            AEROSOL_ABSORPTION_CROSS_SECTION * local_aerosol_density,
            AEROSOL_SCATTERING_CROSS_SECTION * local_aerosol_density,
            get_molecular_absorption_coefficient(altitude) * self.ozone_density,
            get_molecular_scattering_coefficient(altitude) * self.air_density,
        ]
    }

    #[inline]
    fn lookup_multiscattering(&self, cos_theta: f32, normalized_height: f32, d: f32) -> float4 {
        /* Solid angle subtended by the planet from a point at d distance from the planet center. */
        let omega = M_2PI_F * (1.0 - safe_sqrtf(1.0 - sqr(EARTH_RADIUS / d)));
        let T_to_ground = self.lookup_transmittance_at_ground(cos_theta);
        /* We can split the path into Ground <-> Sample <-> Sun.
         * The LUT gives us both T(Sample,Sun) and T(Ground,Sun) = T(Ground,Sample)*T(Sample,Sun),
         * so we can easily compute T(Ground,Sample) from those two. */
        let T_ground_to_sample =
            self.lookup_transmittance_to_sun(0.0) / self.lookup_transmittance_to_sun(normalized_height);
        /* 2nd order scattering from the ground. */
        let L_ground =
            PHASE_ISOTROPIC * omega * (GROUND_ALBEDO * M_1_PI_F) * T_to_ground * T_ground_to_sample * cos_theta;
        /* Fit of Earth's multiple scattering coming from other points in the atmosphere. */
        let L_ms =
            0.02 * make_float4(0.217, 0.347, 0.594, 1.0) * (1.0 / (1.0 + 5.0 * (-17.92 * cos_theta).exp()));
        L_ms + L_ground
    }

    /// Look up a transmittance from the precomputed LUT.
    #[inline]
    fn lookup_transmittance(&self, cos_theta: f32, normalized_altitude: f32) -> float4 {
        let u = saturate(cos_theta * 0.5 + 0.5);
        let v = saturate(normalized_altitude);
        let x = (TRANSMITTANCE_RES_X - 1) as f32 * u;
        let y = (TRANSMITTANCE_RES_Y - 1) as f32 * v;
        let x1 = x as usize;
        let y1 = y as usize;
        let x2 = (x1 + 1).min(TRANSMITTANCE_RES_X - 1);
        let y2 = (y1 + 1).min(TRANSMITTANCE_RES_Y - 1);
        let fx = x - x1 as f32;
        let fy = y - y1 as f32;
        let bottom = mix4(self.lut(y1, x1), self.lut(y1, x2), fx);
        let top = mix4(self.lut(y2, x1), self.lut(y2, x2), fx);
        mix4(bottom, top, fy)
    }

    /* Specialized versions of lookup_transmittance that skip one interpolation. */
    #[inline]
    fn lookup_transmittance_at_ground(&self, cos_theta: f32) -> float4 {
        let u = saturate(cos_theta * 0.5 + 0.5);
        let x = (TRANSMITTANCE_RES_X - 1) as f32 * u;
        let x1 = x as usize;
        let x2 = (x1 + 1).min(TRANSMITTANCE_RES_X - 1);
        let fx = x - x1 as f32;
        mix4(self.lut(0, x1), self.lut(0, x2), fx)
    }

    #[inline]
    fn lookup_transmittance_to_sun(&self, normalized_altitude: f32) -> float4 {
        let v = saturate(normalized_altitude);
        let y = (TRANSMITTANCE_RES_Y - 1) as f32 * v;
        let x = TRANSMITTANCE_RES_X - 1;
        let y1 = y as usize;
        let y2 = (y1 + 1).min(TRANSMITTANCE_RES_Y - 1);
        let fy = y - y1 as f32;
        mix4(self.lut(y1, x), self.lut(y2, x), fy)
    }
}

/// `pixels` has `width * height` pixels of `stride` numbers, of which the first three are written.
#[allow(clippy::too_many_arguments)]
pub fn SKY_multiple_scattering_precompute_texture(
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
    let mut sms = SkyMultipleScattering::new(air_density, aerosol_density, ozone_density);
    sms.precompute_lut();

    /* Clamp altitude to avoid numerical issues. */
    let altitude = clamp(altitude, 1.0, 99999.0) / 1000.0;
    let half_width = width / 2;
    let sun_zenith_cos_angle = (M_PI_2_F - sun_elevation).cos();
    let sun_dir = sun_direction(sun_zenith_cos_angle);
    let rows_per_task = (1024 / width).max(1);

    parallel_for_rows(&mut pixels[..width * height * stride], width * stride, rows_per_task, |y, pixel_row| {
        for x in 0..half_width {
            let uv_x = (x as f32 + 0.5) / width as f32;
            let uv_y = (y as f32 + 0.5) / height as f32;

            let azimuth = M_2PI_F * uv_x;
            /* Apply a non-linear transformation to the elevation to dedicate more texels to the
             * horizon, where having more detail matters. */
            let l = uv_y * 2.0 - 1.0;
            /* [-pi/2, pi/2]. */
            let elev = sqr(l).copysign(l) * M_PI_2_F;
            let ray_dir = make_float3(elev.cos() * azimuth.cos(), elev.cos() * azimuth.sin(), elev.sin());
            let ray_origin = make_float3(0.0, 0.0, EARTH_RADIUS + altitude);
            let atmos_dist = ray_sphere_intersection(ray_origin, ray_dir, ATMOSPHERE_RADIUS);
            let ground_dist = ray_sphere_intersection(ray_origin, ray_dir, EARTH_RADIUS);
            /* If no ground collision then use the distance to the outer atmosphere, else we have a
             * collision with the ground so we use the distance to it. */
            let t_d = if ground_dist < 0.0 { atmos_dist } else { ground_dist };
            let L = sms.get_inscattering(sun_dir, ray_origin, ray_dir, t_d);
            let sky = spectral_to_xyz(L);

            /* Store pixels, and mirror them. */
            for pos_x in [x * stride, (width - x - 1) * stride] {
                pixel_row[pos_x..pos_x + 3].copy_from_slice(&[sky.x, sky.y, sky.z]);
            }
        }
    });
}

/// The colours of the lowest and of the highest point of the sun's disc.
pub fn SKY_multiple_scattering_precompute_sun(
    sun_elevation: f32,
    angular_diameter: f32,
    altitude: f32,
    air_density: f32,
    aerosol_density: f32,
    ozone_density: f32,
) -> ([f32; 3], [f32; 3]) {
    let sms = SkyMultipleScattering::new(air_density, aerosol_density, ozone_density);

    /* Clamp altitude to avoid numerical issues. */
    let altitude = clamp(altitude, 1.0, 99999.0) / 1000.0;
    let half_angular = angular_diameter / 2.0;
    let solid_angle = M_2PI_F * (1.0 - half_angular.cos());
    let normalized_altitude = altitude / ATMOSPHERE_THICKNESS;

    /* Compute 2 pixels for Sun disc: one is the lowest point of the disc, one is the highest. */
    let get_sun_xyz = |elevation: f32| {
        let sun_zenith_cos_angle = (M_PI_2_F - elevation).cos();
        let transmittance_to_sun = sms.get_transmittance(sun_zenith_cos_angle, normalized_altitude);
        let spectrum = SUN_SPECTRAL_IRRADIANCE * transmittance_to_sun / solid_angle;
        let xyz = spectral_to_xyz(spectrum);
        [xyz.x, xyz.y, xyz.z]
    };
    (get_sun_xyz(sun_elevation - half_angular), get_sun_xyz(sun_elevation + half_angular))
}

pub fn SKY_earth_intersection_angle(altitude: f32) -> f32 {
    /* Calculate intersection angle between line passing through viewpoint and Earth surface. */
    M_PI_2_F - (EARTH_RADIUS / (EARTH_RADIUS + altitude / 1000.0)).asin()
}
