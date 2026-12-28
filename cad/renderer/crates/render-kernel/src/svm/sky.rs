/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/sky.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;
use crate::types_image::IMAGE_MISSING_RGBA;
use crate::util::colorspace::*;
use crate::util::image::*;

/* Sky texture */

fn sky_angle_between(thetav: f32, phiv: f32, theta: f32, phi: f32) -> f32 {
    let cospsi = sinf(thetav) * sinf(theta) * cosf(phi - phiv) + cosf(thetav) * cosf(theta);
    safe_acosf(cospsi)
}

/*
 * "A Practical Analytic Model for Daylight"
 * A. J. Preetham, Peter Shirley, Brian Smits
 */
fn sky_perez_function(lam: &[f32; 9], theta: f32, gamma: f32) -> f32 {
    let ctheta = cosf(theta);
    let cgamma = cosf(gamma);

    (1.0 + lam[0] * expf(lam[1] / ctheta)) * (1.0 + lam[2] * expf(lam[3] * gamma) + lam[4] * cgamma * cgamma)
}

fn sky_radiance_preetham(kg: &KernelGlobals, dir: Float3, data: &SVMNodeTexSkyPreethamData) -> Float3 {
    /* convert vector to spherical coordinates */
    let spherical = direction_to_spherical(dir);
    let mut theta = spherical.x;
    let phi = -spherical.y + M_PI_2_F;

    /* angle between sun direction and dir */
    let gamma = sky_angle_between(theta, phi, data.theta, data.phi);

    /* clamp theta to horizon */
    theta = min(theta, M_PI_2_F - 0.001);

    /* compute xyY color space values */
    let x = data.radiance_y * sky_perez_function(&data.config_y, theta, gamma);
    let y = data.radiance_z * sky_perez_function(&data.config_z, theta, gamma);
    let Y = data.radiance_x * sky_perez_function(&data.config_x, theta, gamma);

    /* convert to RGB */
    let xyz = xyY_to_xyz(x, y, Y);
    xyz_to_rgb_clamped(kg, xyz)
}

/*
 * "An Analytic Model for Full Spectral Sky-Dome Radiance"
 * Lukas Hosek, Alexander Wilkie
 */
fn sky_radiance_internal(configuration: &[f32; 9], theta: f32, gamma: f32) -> f32 {
    let ctheta = cosf(theta);
    let cgamma = cosf(gamma);

    let expM = expf(configuration[4] * gamma);
    let rayM = cgamma * cgamma;
    let mieBase = 1.0 + configuration[8] * configuration[8] - 2.0 * configuration[8] * cgamma;
    let mieM = (1.0 + rayM) / (mieBase * sqrtf(mieBase));
    let zenith = sqrtf(ctheta);

    (1.0 + configuration[0] * expf(configuration[1] / (ctheta + 0.01)))
        * (configuration[2]
            + configuration[3] * expM
            + configuration[5] * rayM
            + configuration[6] * mieM
            + configuration[7] * zenith)
}

fn sky_radiance_hosek(kg: &KernelGlobals, dir: Float3, data: &SVMNodeTexSkyPreethamData) -> Float3 {
    /* convert vector to spherical coordinates */
    let spherical = direction_to_spherical(dir);
    let mut theta = spherical.x;
    let phi = -spherical.y + M_PI_2_F;

    /* angle between sun direction and dir */
    let gamma = sky_angle_between(theta, phi, data.theta, data.phi);

    /* clamp theta to horizon */
    theta = min(theta, M_PI_2_F - 0.001);

    /* compute xyz color space values */
    let x = sky_radiance_internal(&data.config_x, theta, gamma) * data.radiance_x;
    let y = sky_radiance_internal(&data.config_y, theta, gamma) * data.radiance_y;
    let z = sky_radiance_internal(&data.config_z, theta, gamma) * data.radiance_z;

    /* convert to RGB and adjust strength */
    xyz_to_rgb_clamped(kg, make_float3(x, y, z)) * (M_2PI_F / 683.0)
}

/* Nishita improved sky model */

pub fn geographical_to_direction(lat: f32, lon: f32) -> Float3 {
    spherical_to_direction(lat - M_PI_2_F, lon - M_PI_2_F)
}

fn sky_radiance_nishita(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    dir: Float3,
    path_flag: u32,
    data: &SVMNodeTexSkyNishitaData,
) -> Float3 {
    /* Definitions */
    let pixel_bottom = make_float3(data.pixel_bottom_x, data.pixel_bottom_y, data.pixel_bottom_z);
    let pixel_top = make_float3(data.pixel_top_x, data.pixel_top_y, data.pixel_top_z);
    let sun_elevation = data.sun_elevation;
    let sun_rotation = data.sun_rotation;
    let angular_diameter = data.angular_diameter;
    let sun_intensity = data.sun_intensity;
    let earth_intersection_angle = data.earth_intersection_angle;
    let sun_disc = angular_diameter >= 0.0;
    let mut xyz = zero_float3();
    let direction = direction_to_spherical(dir);
    let sun_dir = spherical_to_direction(sun_elevation - M_PI_2_F, sun_rotation - M_PI_2_F);
    let sun_dir_angle = precise_angle(dir, sun_dir);
    let half_angular = angular_diameter * 0.5;
    let dir_elevation = M_PI_2_F - direction.x;

    /* If the ray is inside the Sun disc, render it, otherwise render the sky.
     * Alternatively, ignore the Sun if we're evaluating the background texture. */
    if sun_disc
        && sun_dir_angle < half_angular
        && dir_elevation > earth_intersection_angle
        && !((path_flag & PATH_RAY_IMPORTANCE_BAKE) != 0 && kg.data.background.use_sun_guiding != 0)
    {
        /* Sun interpolation */
        let y = ((dir_elevation - sun_elevation) / angular_diameter) + 0.5;
        /* Limb darkening, coefficient is 0.6f */
        let limb_darkening = 1.0 - 0.6 * (1.0 - sqrtf(1.0 - sqr(sun_dir_angle / half_angular)));
        xyz = mix(pixel_bottom, pixel_top, y) * sun_intensity * limb_darkening;
    }

    /* Sky */
    let x = fractf((-direction.y - M_PI_2_F + sun_rotation) * M_1_2PI_F);
    /* Undo the non-linear transformation from the sky LUT */
    let y = copysignf(sqrtf(fabsf(dir_elevation) * M_2_PI_F), dir_elevation) * 0.5 + 0.5;
    xyz += Float3::from(kernel_image_interp(
        kg,
        sd,
        data.texture_id as i32,
        Dual2::from_val(make_float2(x, y)),
        IMAGE_MISSING_RGBA,
    ));

    /* Convert to RGB */
    xyz_to_rgb_clamped(kg, xyz)
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_sky(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    path_flag: u32,
    stack: &mut SVMStack,
    node: &SVMNodeTexSky,
    mut offset: i32,
) -> i32 {
    /* Load data */
    let sky_type = node.sky_type;
    let dir = stack_load_float3(stack, node.dir_offset);
    let rgb;

    /* Preetham and Hosek share the same data */
    if sky_type == NODE_SKY_PREETHAM || sky_type == NODE_SKY_HOSEK {
        let preetham: &SVMNodeTexSkyPreethamData = svm_node_get(kg, &mut offset);

        /* Compute Sky */
        if sky_type == NODE_SKY_PREETHAM {
            rgb = sky_radiance_preetham(kg, dir, preetham);
        } else {
            rgb = sky_radiance_hosek(kg, dir, preetham);
        }
    }
    /* Nishita */
    else {
        let nishita: &SVMNodeTexSkyNishitaData = svm_node_get(kg, &mut offset);

        /* Compute Sky */
        rgb = sky_radiance_nishita(kg, sd, dir, path_flag, nishita);
    }

    stack_store_float3(stack, node.out_offset, rgb);

    offset
}
