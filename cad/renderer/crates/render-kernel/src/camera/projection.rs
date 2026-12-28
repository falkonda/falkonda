/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/camera/projection.h`.

use render_math::*;

use crate::types::*;

/* Equirectangular coordinates <-> Cartesian direction */

/// `(-M_2PI_F, M_PI_F, -M_PI_F, M_PI_F)`
#[inline(always)]
fn equirectangular_range() -> Float4 {
    make_float4(-M_2PI_F, M_PI_F, -M_PI_F, M_PI_F)
}

pub fn direction_to_equirectangular_range(dir: Float3, range: Float4) -> Float2 {
    if is_zero(dir) {
        return zero_float2();
    }

    let u = (atan2f(dir.y, dir.x) - range.y) / range.x;
    let v = (acosf(dir.z / len(dir)) - range.w) / range.z;

    make_float2(u, v)
}

/// `direction_to_equirectangular_range` with derivatives.
pub fn direction_to_equirectangular_range_dual(dir: Dual3, range: Float4) -> Dual2 {
    if is_zero(dir) {
        return Dual2::default();
    }

    let u = (atan2(dir.y(), dir.x()) - range.y) / range.x;
    let v = (acos(dir.z() / len(dir)) - range.w) / range.z;

    make_float2_d(u, v)
}

pub fn equirectangular_range_to_direction(u: f32, v: f32, range: Float4) -> Float3 {
    let phi = range.x * u + range.y;
    let theta = range.z * v + range.w;
    spherical_to_direction(theta, phi)
}

/// `direction_to_equirectangular` and `direction_to_mirrorball` exist with and without derivatives: `Float3` gives
/// `Float2`, `Dual3` gives `Dual2`.
pub trait ProjectDirection: Copy {
    type Output;
    fn direction_to_equirectangular(self) -> Self::Output;
    fn direction_to_mirrorball(self) -> Self::Output;
}

#[inline(always)]
pub fn direction_to_equirectangular<T: ProjectDirection>(dir: T) -> T::Output {
    dir.direction_to_equirectangular()
}

#[inline(always)]
pub fn direction_to_mirrorball<T: ProjectDirection>(dir: T) -> T::Output {
    dir.direction_to_mirrorball()
}

impl ProjectDirection for Float3 {
    type Output = Float2;

    fn direction_to_equirectangular(self) -> Float2 {
        direction_to_equirectangular_range(self, equirectangular_range())
    }

    fn direction_to_mirrorball(self) -> Float2 {
        let mut dir = self;

        /* inverse of mirrorball_to_direction */
        dir.y -= 1.0;

        let div = 2.0 * sqrtf(max(-0.5 * dir.y, 0.0));
        if div > 0.0 {
            dir /= div;
        }

        let u = 0.5 * (dir.x + 1.0);
        let v = 0.5 * (dir.z + 1.0);

        make_float2(u, v)
    }
}

impl ProjectDirection for Dual3 {
    type Output = Dual2;

    fn direction_to_equirectangular(self) -> Dual2 {
        direction_to_equirectangular_range_dual(self, equirectangular_range())
    }

    fn direction_to_mirrorball(self) -> Dual2 {
        let mut dir = self;

        /* inverse of mirrorball_to_direction */
        dir.val.y -= 1.0;

        dir = dir * 0.5 * inversesqrt(-0.5 * dir.y());

        let u = 0.5 * (dir.x() + 1.0);
        let v = 0.5 * (dir.z() + 1.0);

        make_float2_d(u, v)
    }
}

pub fn equirectangular_to_direction(u: f32, v: f32) -> Float3 {
    equirectangular_range_to_direction(u, v, equirectangular_range())
}

pub fn direction_to_central_cylindrical(dir: Float3, range: Float4) -> Float2 {
    let z = dir.z / len(make_float2(dir.x, dir.y));
    let theta = atan2f(dir.y, dir.x);
    let u = inverse_lerp(range.x, range.y, theta);
    let v = inverse_lerp(range.z, range.w, z);
    make_float2(u, v)
}

pub fn central_cylindrical_to_direction(u: f32, v: f32, range: Float4) -> Float3 {
    let theta = mix(range.x, range.y, u);
    let z = mix(range.z, range.w, v);
    make_float3(cosf(theta), sinf(theta), z)
}

/* Fisheye <-> Cartesian direction */

#[inline]
pub fn fisheye_to_direction(theta: f32, u: f32, v: f32, r: f32) -> Float3 {
    let mut phi = safe_acosf(safe_divide(u, r));
    if v < 0.0 {
        phi = -phi;
    }

    make_float3(cosf(theta), -cosf(phi) * sinf(theta), sinf(phi) * sinf(theta))
}

pub fn direction_to_fisheye_equidistant(dir: Float3, fov: f32) -> Float2 {
    let r = atan2f(len(make_float2(dir.y, dir.z)), dir.x) / fov;
    let uv = r * safe_normalize(make_float2(dir.y, dir.z));
    make_float2(0.5 - uv.x, uv.y + 0.5)
}

pub fn fisheye_equidistant_to_direction(mut u: f32, mut v: f32, fov: f32) -> Float3 {
    u = (u - 0.5) * 2.0;
    v = (v - 0.5) * 2.0;

    let r = sqrtf(u * u + v * v);

    if r > 1.0 {
        return zero_float3();
    }

    let theta = r * fov * 0.5;

    fisheye_to_direction(theta, u, v, r)
}

pub fn direction_to_fisheye_equisolid(dir: Float3, lens: f32, width: f32, height: f32) -> Float2 {
    let theta = safe_acosf(dir.x);
    let r = 2.0 * lens * sinf(theta * 0.5);

    let uv = r * safe_normalize(make_float2(dir.y, dir.z));
    make_float2(0.5 - uv.x / width, uv.y / height + 0.5)
}

#[inline]
pub fn fisheye_equisolid_to_direction(mut u: f32, mut v: f32, lens: f32, fov: f32, width: f32, height: f32) -> Float3 {
    u = (u - 0.5) * width;
    v = (v - 0.5) * height;

    let rmax = 2.0 * lens * sinf(fov * 0.25);
    let r = sqrtf(u * u + v * v);

    if r > rmax {
        return zero_float3();
    }

    let theta = 2.0 * asinf(r / (2.0 * lens));

    fisheye_to_direction(theta, u, v, r)
}

#[inline]
pub fn fisheye_lens_polynomial_to_direction(
    mut u: f32,
    mut v: f32,
    coeff0: f32,
    coeffs: Float4,
    fov: f32,
    width: f32,
    height: f32,
) -> Float3 {
    u = (u - 0.5) * width;
    v = (v - 0.5) * height;

    let r = sqrtf(u * u + v * v);
    let r2 = r * r;
    let rr = make_float4(r, r2, r2 * r, r2 * r2);
    let theta = -(coeff0 + dot(coeffs, rr));

    if fabsf(theta) > 0.5 * fov {
        return zero_float3();
    }

    fisheye_to_direction(theta, u, v, r)
}

pub fn direction_to_fisheye_lens_polynomial(
    dir: Float3,
    coeff0: f32,
    coeffs: Float4,
    width: f32,
    height: f32,
) -> Float2 {
    let theta = -safe_acosf(dir.x);

    /* Initialize r with the closed-form solution for the special case
     * coeffs.y = coeffs.z = coeffs.w = 0 */
    let mut r = (theta - coeff0) / coeffs.x;

    let diff_coeffs = make_float4(1.0, 2.0, 3.0, 4.0) * coeffs;

    for _ in 0..20 {
        /* Newton's Method for Finding Roots
         *
         * Given is the result theta = distortion_model(r),
         * we need to find r.
         * Let F(r) := theta - distortion_model(r).
         * Then F(r) = 0 <=> distortion_model(r) = theta
         * Therefore we apply Newton's method for finding a root of F(r).
         * Newton step for the function F:
         * r_n+1 = r_n - F(r_n) / F'(r_n)
         * The addition in the implementation is due to canceling of signs. */
        let old_r = r;
        let r2 = r * r;
        let F_r = theta - (coeff0 + dot(coeffs, make_float4(r, r2, r2 * r, r2 * r2)));
        let dF_r = dot(diff_coeffs, make_float4(1.0, r, r2, r2 * r));
        r += F_r / dF_r;

        /* Early termination if the change is below the threshold */
        if fabsf(r - old_r) < 1e-6 {
            break;
        }
    }

    let uv = r * safe_normalize(make_float2(dir.y, dir.z));
    make_float2(0.5 - uv.x / width, uv.y / height + 0.5)
}

/* Mirror Ball <-> Cartesian direction. */

pub fn mirrorball_to_direction(u: f32, v: f32) -> Float3 {
    /* point on sphere */
    let mut dir = zero_float3();

    dir.x = 2.0 * u - 1.0;
    dir.z = 2.0 * v - 1.0;

    if dir.x * dir.x + dir.z * dir.z > 1.0 {
        return zero_float3();
    }

    dir.y = -sqrtf(max(1.0 - dir.x * dir.x - dir.z * dir.z, 0.0));

    /* reflection */
    let I = make_float3(0.0, -1.0, 0.0);

    2.0 * dot(dir, I) * dir - I
}

/// Single face of a equiangular cube map projection as described in
/// https://blog.google/products/google-ar-vr/bringing-pixels-front-and-center-vr-video/
pub fn equiangular_cubemap_face_to_direction(mut u: f32, mut v: f32) -> Float3 {
    u = tanf((0.5 - u) * M_PI_2_F);
    v = tanf((v - 0.5) * M_PI_2_F);

    normalize(make_float3(1.0, u, v))
}

pub fn direction_to_equiangular_cubemap_face(dir: Float3) -> Float2 {
    let u = 0.5 - atan2f(dir.y, dir.x) * 2.0 / M_PI_F;
    let v = atan2f(dir.z, dir.x) * 2.0 / M_PI_F + 0.5;

    make_float2(u, v)
}

#[inline]
pub fn panorama_to_direction(cam: &KernelCamera, u: f32, v: f32) -> Float3 {
    if cfg!(target_arch = "nvptx64") {
        panic!(); /* See `card_cannot`. */
    }
    match cam.panorama_type {
        PANORAMA_EQUIRECTANGULAR => equirectangular_range_to_direction(u, v, cam.equirectangular_range),
        PANORAMA_EQUIANGULAR_CUBEMAP_FACE => equiangular_cubemap_face_to_direction(u, v),
        PANORAMA_MIRRORBALL => mirrorball_to_direction(u, v),
        PANORAMA_FISHEYE_EQUIDISTANT => fisheye_equidistant_to_direction(u, v, cam.fisheye_fov),
        PANORAMA_FISHEYE_LENS_POLYNOMIAL => fisheye_lens_polynomial_to_direction(
            u,
            v,
            cam.fisheye_lens_polynomial_bias,
            cam.fisheye_lens_polynomial_coefficients,
            cam.fisheye_fov,
            cam.sensorwidth,
            cam.sensorheight,
        ),
        PANORAMA_CENTRAL_CYLINDRICAL => central_cylindrical_to_direction(u, v, cam.central_cylindrical_range),
        /* PANORAMA_FISHEYE_EQUISOLID */
        _ => fisheye_equisolid_to_direction(
            u,
            v,
            cam.fisheye_lens,
            cam.fisheye_fov,
            cam.sensorwidth,
            cam.sensorheight,
        ),
    }
}

#[inline]
pub fn direction_to_panorama(cam: &KernelCamera, dir: Float3) -> Float2 {
    if cfg!(target_arch = "nvptx64") {
        panic!(); /* See `card_cannot`. */
    }
    match cam.panorama_type {
        PANORAMA_EQUIRECTANGULAR => direction_to_equirectangular_range(dir, cam.equirectangular_range),
        PANORAMA_EQUIANGULAR_CUBEMAP_FACE => direction_to_equiangular_cubemap_face(dir),
        PANORAMA_MIRRORBALL => direction_to_mirrorball(dir),
        PANORAMA_FISHEYE_EQUIDISTANT => direction_to_fisheye_equidistant(dir, cam.fisheye_fov),
        PANORAMA_FISHEYE_LENS_POLYNOMIAL => direction_to_fisheye_lens_polynomial(
            dir,
            cam.fisheye_lens_polynomial_bias,
            cam.fisheye_lens_polynomial_coefficients,
            cam.sensorwidth,
            cam.sensorheight,
        ),
        PANORAMA_CENTRAL_CYLINDRICAL => direction_to_central_cylindrical(dir, cam.central_cylindrical_range),
        /* PANORAMA_FISHEYE_EQUISOLID */
        _ => direction_to_fisheye_equisolid(dir, cam.fisheye_lens, cam.sensorwidth, cam.sensorheight),
    }
}

#[inline]
pub fn spherical_stereo_transform(cam: &KernelCamera, P: &mut Float3, D: &mut Float3) {
    let mut interocular_offset = cam.interocular_offset;

    /* Interocular offset of zero means either non stereo, or stereo without
     * spherical stereo. */
    debug_assert!(interocular_offset != 0.0);

    if cam.pole_merge_angle_to > 0.0 {
        let pole_merge_angle_from = cam.pole_merge_angle_from;
        let pole_merge_angle_to = cam.pole_merge_angle_to;
        let altitude = fabsf(safe_asinf(D.z));
        if altitude > pole_merge_angle_to {
            interocular_offset = 0.0;
        } else if altitude > pole_merge_angle_from {
            let fac = (altitude - pole_merge_angle_from) / (pole_merge_angle_to - pole_merge_angle_from);
            let fade = cosf(fac * M_PI_2_F);
            interocular_offset *= fade;
        }
    }

    let up = make_float3(0.0, 0.0, 1.0);
    let side = normalize(cross(*D, up));
    let stereo_offset = side * interocular_offset;

    *P += stereo_offset;

    /* Convergence distance is FLT_MAX in the case of parallel convergence mode,
     * no need to modify direction in this case either. */
    let convergence_distance = cam.convergence_distance;

    if convergence_distance != FLT_MAX {
        let screen_offset = convergence_distance * (*D);
        *D = normalize(screen_offset - stereo_offset);
    }
}
