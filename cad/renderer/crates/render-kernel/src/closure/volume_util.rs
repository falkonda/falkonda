/* SPDX-FileCopyrightText: 2011-2024 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/volume_util.h`.

use render_math::*;

use crate::generic::{Float3Type, ScalarType};

/// Given a random number, sample a direction that makes an angle of theta with direction D.
pub fn phase_sample_direction(D: Float3, cos_theta: f32, rand: f32) -> Float3 {
    let phi = M_2PI_F * rand;
    let dir = spherical_cos_to_direction(cos_theta, phi);

    let mut T = zero_float3();
    let mut B = zero_float3();
    make_orthonormals(D, &mut T, &mut B);
    to_global(dir, T, B, D)
}

/// Given cosine between rays, return probability density that a photon bounces
/// to that direction. The g parameter controls how different it is from the
/// uniform sphere. g=0 uniform diffuse-like, g=1 close to sharp single ray.
pub fn phase_henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    if fabsf(g) < 1e-3 {
        return M_1_4PI_F;
    }
    let fac = 1.0 + g * (g - 2.0 * cos_theta);
    (1.0 - sqr(g)) / (M_4PI_F * fac * safe_sqrtf(fac))
}
pub fn phase_henyey_greenstein_sample(D: Float3, g: f32, rand: Float2, pdf: &mut f32) -> Float3 {
    let mut cos_theta = 1.0 - 2.0 * rand.x;
    if fabsf(g) >= 1e-3 {
        let k = (1.0 - sqr(g)) / (1.0 - g * cos_theta);
        cos_theta = (1.0 + sqr(g) - sqr(k)) / (2.0 * g);
    }

    *pdf = phase_henyey_greenstein(cos_theta, g);

    phase_sample_direction(D, cos_theta, rand.y)
}
/// Given cosine between rays, return probability density that a photon bounces to that direction
/// according to the constant Rayleigh phase function.
/// See https://doi.org/10.1364/JOSAA.28.002436 for details.
pub fn phase_rayleigh(cos_theta: f32) -> f32 {
    (0.1875 * M_1_PI_F) * (1.0 + sqr(cos_theta))
}

pub fn phase_rayleigh_sample(D: Float3, rand: Float2, pdf: &mut f32) -> Float3 {
    let a = 2.0 - 4.0 * rand.x;
    /* Metal doesn't have cbrtf, but since we compute u - 1/u anyways, we can just as well
     * use the inverse cube root for which there is a simple Quake-style fast implementation. */
    let inv_u = -fast_inv_cbrtf(sqrtf(1.0 + sqr(a)) + a);
    let cos_theta = 1.0 / inv_u - inv_u;
    *pdf = phase_rayleigh(cos_theta);

    phase_sample_direction(D, cos_theta, rand.y)
}

/// Given cosine between rays, return probability density that a photon bounces to that direction
/// according to the Draine phase function. This is a generalization of the Henyey-Greenstein
/// function which bridges the cases of HG and Rayleigh scattering. The parameter g mainly controls
/// the first moment <cos theta>, and alpha the second moment <cos2 theta> of the exact phase
/// function. alpha=0 reduces to HG function, g=0, alpha=1 reduces to Rayleigh function, alpha=1
/// reduces to Cornette-Shanks function.
/// See https://doi.org/10.1086/379118 for details.
pub fn phase_draine(cos_theta: f32, g: f32, alpha: f32) -> f32 {
    /* Check special cases. */
    if fabsf(g) < 1e-3 && alpha > 0.999 {
        return phase_rayleigh(cos_theta);
    }
    if fabsf(alpha) < 1e-3 {
        return phase_henyey_greenstein(cos_theta, g);
    }

    let g2 = sqr(g);
    let fac = 1.0 + g2 - 2.0 * g * cos_theta;
    ((1.0 - g2) * (1.0 + alpha * sqr(cos_theta)))
        / ((1.0 + (alpha * (1.0 + 2.0 * g2)) * (1.0 / 3.0)) * M_4PI_F * fac * sqrtf(fac))
}

/// Adapted from the HLSL code provided in https://research.nvidia.com/labs/rtr/approximate-mie/
pub fn phase_draine_sample_cos(g: f32, alpha: f32, rand: f32) -> f32 {
    if fabsf(g) < 1e-2 {
        /* Special case to prevent division by zero.
         * The sample technique is similar as in https://doi.org/10.1364/JOSAA.28.002436. */
        let inv_alpha = 1.0 / alpha;
        let b_2 = (3.0 + alpha) * inv_alpha * (0.5 - rand);
        let inv_u = -fast_inv_cbrtf(b_2 + sqrtf(sqr(b_2) + sqr(inv_alpha) * inv_alpha));
        return 1.0 / inv_u - inv_u / alpha;
    }
    let g2 = sqr(g);
    let g3 = g * g2;
    let g4 = sqr(g2);
    let g6 = g2 * g4;
    let pgp1_2 = sqr(1.0 + g2);
    let T1a = alpha * (g4 - 1.0);
    let T1a3 = sqr(T1a) * T1a;
    let T2 = -1296.0 * (g2 - 1.0) * (alpha - alpha * g2) * T1a * (4.0 * g2 + alpha * pgp1_2);
    let T9 = 2.0 + g2 + g3 * (1.0 + 2.0 * g2) * (2.0 * rand - 1.0);
    let T3 = 3.0 * g2 * (1.0 + g * (2.0 * rand - 1.0)) + alpha * T9;
    let T4a = 432.0 * T1a3 + T2 + 432.0 * (alpha * (1.0 - g2)) * sqr(T3);
    let T10 = alpha * (2.0 * g4 - g2 - g6);
    let T4b = 144.0 * T10;
    let T4b3 = sqr(T4b) * T4b;
    let T4 = T4a + sqrtf(-4.0 * T4b3 + sqr(T4a));
    let inv_T4p3 = fast_inv_cbrtf(T4);
    let T8 = 48.0 * M_CBRT2_F * T10;
    let T6 = (2.0 * T1a + T8 * inv_T4p3 + 1.0 / (3.0 * M_CBRT2_F * inv_T4p3)) / (alpha * (1.0 - g2));
    let T5 = 6.0 * (1.0 + g2) + T6;
    let T7 = 6.0 * (1.0 + g2) - (8.0 * T3) / (alpha * (g2 - 1.0) * sqrtf(T5)) - T6;
    (1.0 + g2 - 0.25 * sqr(sqrtf(T7) - sqrtf(T5))) / (2.0 * g)
}

pub fn phase_draine_sample(D: Float3, g: f32, alpha: f32, rand: Float2, pdf: &mut f32) -> Float3 {
    /* Check special cases. */
    if fabsf(g) < 1e-3 && alpha > 0.999 {
        return phase_rayleigh_sample(D, rand, pdf);
    }
    if fabsf(alpha) < 1e-3 {
        return phase_henyey_greenstein_sample(D, g, rand, pdf);
    }

    let cos_theta = phase_draine_sample_cos(g, alpha, rand.x);
    *pdf = phase_draine(cos_theta, g, alpha);

    phase_sample_direction(D, cos_theta, rand.y)
}

pub fn phase_fournier_forand_delta(n: f32, sin_htheta_sqr: f32) -> f32 {
    let u = 4.0 * sin_htheta_sqr;
    u / (3.0 * sqr(n - 1.0))
}

#[inline]
pub fn phase_fournier_forand_coeffs(B: f32, IOR: f32) -> Float3 {
    let d90 = phase_fournier_forand_delta(IOR, 0.5);
    let d180 = phase_fournier_forand_delta(IOR, 1.0);
    let v = -logf(2.0 * B * (d90 - 1.0) + 1.0) / logf(d90);
    make_float3(IOR, v, (powf(d180, -v) - 1.0) / (d180 - 1.0))
}

/// Given cosine between rays, return probability density that a photon bounces to that direction
/// according to the Fournier-Forand phase function. The n parameter is the particle index of
/// refraction and controls how much of the light is refracted. B is the particle backscatter
/// fraction, B = b_b / b.
/// See https://doi.org/10.1117/12.366488 for details.
#[inline]
pub fn phase_fournier_forand_impl(
    cos_theta: f32,
    delta: f32,
    pow_delta_v: f32,
    v: f32,
    sin_htheta_sqr: f32,
    pf_coeff: f32,
) -> f32 {
    let m_delta = 1.0 - delta;
    let m_pow_delta_v = 1.0 - pow_delta_v;

    let mut pf;
    if fabsf(m_delta) < 1e-3 {
        /* Special case (first-order Taylor expansion) to avoid singularity at delta near 1.0 */
        pf = v * ((v - 1.0) - (v + 1.0) / sin_htheta_sqr) * (1.0 / (8.0 * M_PI_F));
        pf += v * (v + 1.0) * m_delta * (2.0 * (v - 1.0) - (2.0 * v + 1.0) / sin_htheta_sqr) * (1.0 / (24.0 * M_PI_F));
    } else {
        pf = (v * m_delta - m_pow_delta_v + (delta * m_pow_delta_v - v * m_delta) / sin_htheta_sqr)
            / (M_4PI_F * sqr(m_delta) * pow_delta_v);
    }
    pf += pf_coeff * (3.0 * sqr(cos_theta) - 1.0);
    pf
}

pub fn phase_fournier_forand(cos_theta: f32, coeffs: Float3) -> f32 {
    if fabsf(cos_theta) >= 1.0 {
        return 0.0;
    }

    let n = coeffs.x;
    let v = coeffs.y;
    let pf_coeff = coeffs.z * (1.0 / (16.0 * M_PI_F));
    let sin_htheta_sqr = 0.5 * (1.0 - cos_theta); /* `sin^2(theta / 2)`. */
    let delta = phase_fournier_forand_delta(n, sin_htheta_sqr);

    phase_fournier_forand_impl(cos_theta, delta, powf(delta, v), v, sin_htheta_sqr, pf_coeff)
}

pub fn phase_fournier_forand_newton(rand: f32, coeffs: Float3) -> f32 {
    let n = coeffs.x;
    let v = coeffs.y;
    let cdf_coeff = coeffs.z * (1.0 / 8.0);
    let pf_coeff = coeffs.z * (1.0 / (16.0 * M_PI_F));

    let mut cos_theta: f32 = 0.642_787_609_68; /* Initial guess: 50 degrees */
    for _ in 0..20 {
        let sin_htheta_sqr = 0.5 * (1.0 - cos_theta); /* `sin^2(theta / 2)`. */
        let delta = phase_fournier_forand_delta(n, sin_htheta_sqr);
        let pow_delta_v = powf(delta, v);
        let m_delta = 1.0 - delta;
        let m_pow_delta_v = 1.0 - pow_delta_v;

        /* Evaluate CDF and phase functions */
        let mut cdf;
        if fabsf(m_delta) < 1e-3 {
            /* Special case (first-order Taylor expansion) to avoid singularity at delta near 1.0 */
            cdf = 1.0 + v * (1.0 - sin_htheta_sqr) * (1.0 - 0.5 * (v + 1.0) * m_delta);
        } else {
            cdf = (1.0 - pow_delta_v * delta - m_pow_delta_v * sin_htheta_sqr) / (m_delta * pow_delta_v);
        }
        cdf += cdf_coeff * cos_theta * (1.0 - sqr(cos_theta));
        let pf = phase_fournier_forand_impl(cos_theta, delta, pow_delta_v, v, sin_htheta_sqr, pf_coeff);

        /* Perform Newton iteration step */
        let mut new_cos_theta = cos_theta + M_1_2PI_F * (cdf - rand) / pf;

        /* Don't step off past 1.0, approach the peak slowly */
        if new_cos_theta >= 1.0 {
            new_cos_theta = max(mix(cos_theta, 1.0, 0.5), 0.99);
        }
        if fabsf(cos_theta - new_cos_theta) < 1e-6 || new_cos_theta == 1.0 {
            return new_cos_theta;
        }
        cos_theta = new_cos_theta;
    }
    /* Reached iteration limit, so give up and use what we have. */
    cos_theta
}

pub fn phase_fournier_forand_sample(D: Float3, coeffs: Float3, rand: Float2, pdf: &mut f32) -> Float3 {
    let cos_theta = phase_fournier_forand_newton(rand.x, coeffs);
    *pdf = phase_fournier_forand(cos_theta, coeffs);

    phase_sample_direction(D, cos_theta, rand.y)
}

/// We approximate the Mie phase function for water droplets with diameters 0 < d < 50 um using a
/// mixture of Draine and Henyey-Greenstein, following
/// "An Approximate Mie Scattering Function for Fog and Cloud Rendering (Supplemental)"
/// https://research.nvidia.com/labs/rtr/approximate-mie/publications/approximate-mie-supplemental.pdf
/// For d > 1, the phase function is strong forward-scattering. For d very close to 0, the phase
/// function is a mixture of Henyey-Greenstein and Rayleigh.
pub fn phase_mie_fitted_parameters(d: f32, g_HG: &mut f32, g_D: &mut f32, alpha: &mut f32, w: &mut f32) {
    let d = fmaxf(d, 0.0);
    if d <= 0.1 {
        /* Eq (11 - 14). */
        *g_HG = 13.8 * sqr(d);
        *g_D = 1.1456 * d * fast_sinf(9.29044 * d);
        *alpha = 250.0;
        *w = 0.252977 - 312.983 * powf(d, 4.3);
    } else if d < 1.5 {
        /* Eq (15 - 18). */
        let log_d = fast_logf(d);
        *g_HG = 0.862 - 0.143 * sqr(log_d);
        let a = (log_d - 0.238604) * (log_d + 1.00667);
        let b = 0.507522 - 0.15677 * log_d;
        let c = 1.19692 * fast_cosf(a / b) + 1.37932 * log_d + 0.0625835;
        *g_D = 0.379685 * fast_cosf(c) + 0.344213;
        *alpha = 250.0;
        *w = 0.146209 * fast_cosf(3.38707 * log_d + 2.11193) + 0.316072 + 0.0778917 * log_d;
    } else if d < 5.0 {
        /* Eq (19 - 22). */
        let log_d = fast_logf(d);
        *g_HG = 0.0604931 * fast_logf(log_d) + 0.940256;
        *g_D = 0.500411 - (0.081287 / (-2.0 * log_d + fast_tanf(log_d) + 1.27551));
        *alpha = 7.30354 * log_d + 6.31675;
        let temp = fast_cosf(5.68947 * (fast_logf(log_d) - 0.0292149));
        *w = 0.026914 * (log_d - temp) + 0.3764;
    } else {
        /* Eq (7 - 10). */
        *g_HG = fast_expf(-0.0990567 / (d - 1.67154));
        *g_D = fast_expf(-2.20679 / (d + 3.91029) - 0.428934);
        *alpha = fast_expf(3.62489 - 8.29288 / (d + 5.52825));
        *w = fast_expf(-0.599085 / (d - 0.641583) - 0.665888);
    }
}

/* Coefficients for interior volume, OpenPBR Surface specification v1.1, Eq. (50-53). */

/// Volume does not support derivatives: with `Dual3` they are zero in the result.
#[inline(always)]
pub fn interior_volume_scatter<T: Float3Type>(transmission_scatter: T, transmission_depth: T::Scalar) -> T {
    let transmission_depth = transmission_depth.val();
    if transmission_depth == 0.0 {
        return T::from_val(zero_float3());
    }

    T::from_val(saturate(transmission_scatter.val()) / transmission_depth)
}

/// Volume does not support derivatives: with `Dual3` they are zero in the result.
#[inline(always)]
pub fn interior_volume_absorption<T: Float3Type>(
    transmission_color: T,
    sigma_s: T,
    transmission_depth: T::Scalar,
) -> T {
    let transmission_depth = transmission_depth.val();
    if transmission_depth == 0.0 {
        return T::from_val(zero_float3());
    }

    let sigma_t = -log(clamp(transmission_color.val(), make_float3_f(1e-5), one_float3())) / transmission_depth;
    let mut sigma_a = sigma_t - sigma_s.val();
    let sigma_a_min = reduce_min(sigma_a);
    if sigma_a_min < 0.0 {
        sigma_a = sigma_a - sigma_a_min;
    }
    T::from_val(sigma_a)
}
