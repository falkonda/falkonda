/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/sample/mapping.h`.

use render_math::*;

/// Distribute 2D uniform random samples on [0, 1] over unit disk [-1, 1], with concentric mapping
/// to better preserve stratification for some RNG sequences.
#[inline]
pub fn sample_uniform_disk(rand: Float2) -> Float2 {
    let phi;
    let r;
    let a = 2.0 * rand.x - 1.0;
    let b = 2.0 * rand.y - 1.0;

    if a == 0.0 && b == 0.0 {
        return zero_float2();
    }

    if a * a > b * b {
        r = a;
        phi = M_PI_4_F * (b / a);
    } else {
        r = b;
        phi = M_PI_2_F - M_PI_4_F * (a / b);
    }

    polar_to_cartesian(r, phi)
}

/// return an orthogonal tangent and bitangent given a normal and tangent that
/// may not be exactly orthogonal
#[inline]
pub fn make_orthonormals_tangent(N: Float3, T: Float3, a: &mut Float3, b: &mut Float3) {
    *b = normalize(cross(N, T));
    *a = cross(*b, N);
}

#[inline]
pub fn make_orthonormals_safe_tangent(N: Float3, T: Float3, a: &mut Float3, b: &mut Float3) {
    *b = safe_normalize(cross(N, T));
    if len_squared(*b) < 0.99 {
        /* Normalization failed, so fall back to basic orthonormals. */
        make_orthonormals(N, a, b);
    } else {
        *a = cross(*b, N);
    }
}

/// sample direction with cosine weighted distributed in hemisphere
#[inline]
pub fn sample_cos_hemisphere(N: Float3, rand_in: Float2, wo: &mut Float3, pdf: &mut f32) {
    let rand = sample_uniform_disk(rand_in);
    let costheta = safe_sqrtf(1.0 - len_squared(rand));

    let mut T = zero_float3();
    let mut B = zero_float3();
    make_orthonormals(N, &mut T, &mut B);
    *wo = rand.x * T + rand.y * B + costheta * N;
    *pdf = costheta * M_1_PI_F;
}

#[inline]
pub fn pdf_cos_hemisphere(N: Float3, D: Float3) -> f32 {
    let cos_theta = dot(N, D);
    if cos_theta > 0.0 { cos_theta * M_1_PI_F } else { 0.0 }
}

/// sample direction uniformly distributed in hemisphere
#[inline]
pub fn sample_uniform_hemisphere(N: Float3, rand: Float2, wo: &mut Float3, pdf: &mut f32) {
    let mut xy = sample_uniform_disk(rand);
    let z = 1.0 - len_squared(xy);

    xy *= safe_sqrtf(z + 1.0);

    let mut T = zero_float3();
    let mut B = zero_float3();
    make_orthonormals(N, &mut T, &mut B);

    *wo = xy.x * T + xy.y * B + z * N;
    *pdf = M_1_2PI_F;
}

#[inline]
pub fn pdf_uniform_cone(N: Float3, D: Float3, angle: f32) -> f32 {
    let z = precise_angle(N, D);
    if z < angle {
        return M_1_2PI_F / one_minus_cos(angle);
    }
    0.0
}

/// Uniformly sample a direction in a cone of given angle around `N`. Use concentric mapping to
/// better preserve stratification. Return the angle between `N` and the sampled direction as
/// `cos_theta`.
/// Pass `1 - cos(angle)` as argument instead of `angle` to alleviate precision issues at small
/// angles (see sphere light for reference).
#[inline]
pub fn sample_uniform_cone(
    N: Float3,
    one_minus_cos_angle: f32,
    rand: Float2,
    cos_theta: &mut f32,
    pdf: &mut f32,
) -> Float3 {
    if one_minus_cos_angle > 0.0 {
        /* Remap radius to get a uniform distribution w.r.t. solid angle on the cone.
         * The logic to derive this mapping is as follows:
         *
         * Sampling a cone is comparable to sampling the hemisphere, we just restrict theta. Therefore,
         * the same trick of first sampling the unit disk and the projecting the result up towards the
         * hemisphere by calculating the appropriate z coordinate still works.
         *
         * However, by itself this results in cosine-weighted hemisphere sampling, so we need some kind
         * of remapping. Cosine-weighted hemisphere and uniform cone sampling have the same conditional
         * PDF for phi (both are constant), so we only need to think about theta, which corresponds
         * directly to the radius.
         *
         * To find this mapping, we consider the simplest sampling strategies for cosine-weighted
         * hemispheres and uniform cones. In both, phi is chosen as `2pi * random()`. For the former,
         * `r_disk(rand) = sqrt(rand)`. This is just naive disk sampling, since the projection to the
         * hemisphere doesn't change the radius.
         * For the latter, `r_cone(rand) = sin_from_cos(mix(cos_angle, 1, rand))`.
         *
         * So, to remap, we just invert r_disk `(-> rand(r_disk) = r_disk^2)` and insert it into
         * r_cone: `r_cone(r_disk) = r_cone(rand(r_disk)) = sin_from_cos(mix(cos_angle, 1, r_disk^2))`.
         * In practice, we need to replace `rand` with `1 - rand` to preserve the stratification,
         * but since it's uniform, that's fine. */
        let mut xy = sample_uniform_disk(rand);
        let r2 = len_squared(xy);

        /* Equivalent to `mix(cos_angle, 1.0f, 1.0f - r2)`. */
        *cos_theta = 1.0 - r2 * one_minus_cos_angle;

        /* Remap disk radius to cone radius, equivalent to `xy *= sin_theta / sqrt(r2)`. */
        xy *= safe_sqrtf(one_minus_cos_angle * (2.0 - one_minus_cos_angle * r2));

        *pdf = M_1_2PI_F / one_minus_cos_angle;

        let mut T = zero_float3();
        let mut B = zero_float3();
        make_orthonormals(N, &mut T, &mut B);
        return xy.x * T + xy.y * B + *cos_theta * N;
    }

    *cos_theta = 1.0;
    *pdf = 1.0;

    N
}

/// sample uniform point on the surface of a sphere
#[inline]
pub fn sample_uniform_sphere(rand: Float2) -> Float3 {
    let z = 1.0 - 2.0 * rand.x;
    let r = sin_from_cos(z);
    let phi = M_2PI_F * rand.y;

    make_float3_2(polar_to_cartesian(r, phi), z)
}

/// sample point in unit polygon with given number of corners and rotation
#[inline]
pub fn regular_polygon_sample(corners: f32, mut rotation: f32, rand: Float2) -> Float2 {
    let mut u = rand.x;
    let mut v = rand.y;

    /* sample corner number and reuse u */
    let corner = floorf(u * corners);
    u = u * corners - corner;

    /* uniform sampled triangle weights */
    u = sqrtf(u);
    v = v * u;
    u = 1.0 - u;

    /* point in triangle */
    let angle = M_PI_F / corners;
    let p = make_float2((u + v) * cosf(angle), (u - v) * sinf(angle));

    /* rotate */
    rotation += corner * 2.0 * angle;

    let cr = cosf(rotation);
    let sr = sinf(rotation);

    make_float2(cr * p.x - sr * p.y, sr * p.x + cr * p.y)
}

/// Generate random variable x following geometric distribution p(x) = r * (1 - r)^x, 0 <= p <= 1.
/// Also compute the probability mass function pmf.
/// The sampled order is truncated at `cut_off`, which is `i32::MAX` where the original leaves it out.
#[inline]
pub fn sample_geometric_distribution(rand: f32, r: f32, pmf: &mut f32, cut_off: i32) -> i32 {
    let n = min(float_to_int(floorf(logf(rand) / logf(1.0 - r))), cut_off);
    *pmf = if n == cut_off { powf(1.0 - r, n as f32) } else { r * powf(1.0 - r, n as f32) };
    n
}

/// `sample_exponential_distribution(rand, lambda)`
///
/// Generate random variable x following exponential distribution p(x) = lambda * exp(-lambda * x),
/// where lambda > 0 is the rate parameter.
#[inline]
pub fn sample_exponential_distribution(rand: f32, lambda: f32) -> f32 {
    -logf(1.0 - rand) / lambda
}

/// `sample_exponential_distribution(rand, lambda, t)`: within an interval.
///
/// Generate random variable x following bounded exponential distribution
/// p(x) = lambda * exp(-lambda * x) / (exp(-lambda * t.min) - exp(-lambda * t.max)),
/// where lambda > 0 is the rate parameter.
/// The generated sample lies in (t.min, t.max).
#[inline]
pub fn sample_exponential_distribution_interval(rand: f32, lambda: f32, t: Interval<f32>) -> f32 {
    let attenuation = 1.0 - expf(lambda * (t.min - t.max));
    clamp(t.min - logf(1.0 - rand * attenuation) / lambda, t.min, t.max)
}

#[inline]
pub fn pdf_exponential_distribution(x: f32, lambda: Spectrum, t: Interval<f32>) -> Spectrum {
    let attenuation = exp(-lambda * t.min) - exp(-lambda * t.max);
    safe_divide(lambda * exp(-lambda * clamp(x, t.min, t.max)), attenuation)
}
