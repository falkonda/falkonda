/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bssrdf.h`.

use render_math::*;

use crate::closure::alloc::closure_alloc;
use crate::closure::bsdf_diffuse::bsdf_diffuse_setup;
use crate::closure::closure_struct;
use crate::svm::types::*;
use crate::types::*;

closure_struct! {
    ClosureData;
    pub struct Bssrdf {
        pub radius: Spectrum,
        pub albedo: Spectrum,
        pub anisotropy: f32,
        /// Parameters for refractive entry bounce.
        pub ior: f32,
        pub alpha: f32,
    }
}

/* Random Walk BSSRDF */

fn bssrdf_dipole_compute_Rd(alpha_prime: f32, fourthirdA: f32) -> f32 {
    let s = sqrtf(3.0 * (1.0 - alpha_prime));
    0.5 * alpha_prime * (1.0 + expf(-fourthirdA * s)) * expf(-s)
}

pub fn bssrdf_dipole_compute_alpha_prime(rd: f32, fourthirdA: f32) -> f32 {
    /* Little Newton solver. */
    if rd < 1e-4 {
        return 0.0;
    }
    if rd >= 0.995 {
        return 0.999999;
    }

    let mut x0 = 0.0;
    let mut x1 = 1.0;
    let mut xmid = 0.0;

    const max_num_iterations: i32 = 12;
    for _ in 0..max_num_iterations {
        xmid = 0.5 * (x0 + x1);
        let fmid = bssrdf_dipole_compute_Rd(xmid, fourthirdA);
        if fmid < rd {
            x0 = xmid;
        } else {
            x1 = xmid;
        }
    }

    xmid
}

pub fn bssrdf_setup_radius(bssrdf: &mut Bssrdf, type_: ClosureType) {
    if type_ == CLOSURE_BSSRDF_BURLEY_ID || type_ == CLOSURE_BSSRDF_RANDOM_WALK_LEGACY_ID {
        /* Scale mean free path length so that Burley and Random Walk Legacy look similar to before. */
        bssrdf.radius *= 0.25 * M_1_PI_F;
    } else if type_ == CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID {
        /* Adjust radius based on IOR and albedo. */
        let inv_eta = 1.0 / bssrdf.ior;
        let F_dr = inv_eta * (-1.440 * inv_eta + 0.710) + 0.668 + 0.0636 * bssrdf.ior;
        let fourthirdA = (4.0 / 3.0) * (1.0 + F_dr) / (1.0 - F_dr); /* From Jensen's `Fdr` ratio formula. */

        let mut alpha_prime = zero_spectrum();
        for i in 0..SPECTRUM_CHANNELS {
            alpha_prime[i] = bssrdf_dipole_compute_alpha_prime(bssrdf.albedo[i], fourthirdA);
        }

        bssrdf.radius *= sqrt(3.0 * (one_spectrum() - alpha_prime));
    }
}

/* Christensen-Burley BSSRDF.
 *
 * Approximate Reflectance Profiles from
 * http://graphics.pixar.com/library/ApproxBSSRDF/paper.pdf
 */

/// This is a bit arbitrary, just need big enough radius so it matches
/// the mean free length, but still not too big so sampling is still
/// effective.
const BURLEY_TRUNCATE: f32 = 16.0;
/// cdf(BURLEY_TRUNCATE)
const BURLEY_TRUNCATE_CDF: f32 = 0.9963790093708328;

#[inline(always)]
pub fn bssrdf_burley_fitting(A: f32) -> f32 {
    /* Diffuse surface transmission, equation (6). */
    1.9 - A + 3.5 * (A - 0.8) * (A - 0.8)
}

/// Scale mean free path length so it gives similar looking result
/// to Cubic and Gaussian models.
#[inline(always)]
pub fn bssrdf_burley_compatible_mfp(r: Spectrum) -> Spectrum {
    0.25 * M_1_PI_F * r
}

/// The closure's data is a `Bssrdf`.
pub fn bssrdf_burley_setup(sc: &mut ShaderClosure) {
    let mut bssrdf: Bssrdf = sc.get();
    /* Mean free path length. */
    let l = bssrdf_burley_compatible_mfp(bssrdf.radius);
    /* Surface albedo. */
    let A = bssrdf.albedo;
    let mut s = zero_spectrum();
    for i in 0..SPECTRUM_CHANNELS {
        s[i] = bssrdf_burley_fitting(A[i]);
    }

    bssrdf.radius = l / s;
    sc.set(&bssrdf);
}

pub fn bssrdf_burley_eval(d: f32, r: f32) -> f32 {
    let Rm = BURLEY_TRUNCATE * d;

    if r >= Rm {
        return 0.0;
    }

    /* Burley reflectance profile, equation (3).
     *
     * NOTES:
     * - Surface albedo is already included into `sc->weight`, no need to
     *   multiply by this term here.
     * - This is normalized diffuse model, so the equation is multiplied
     *   by `2*pi`, which also matches `cdf()`.
     */
    let exp_r_3_d = expf(-r / (3.0 * d));
    let exp_r_d = exp_r_3_d * exp_r_3_d * exp_r_3_d;
    (exp_r_d + exp_r_3_d) / (4.0 * d)
}

pub fn bssrdf_burley_pdf(d: f32, r: f32) -> f32 {
    if r == 0.0 {
        return 0.0;
    }

    bssrdf_burley_eval(d, r) * (1.0 / BURLEY_TRUNCATE_CDF)
}

/// Invert the CDF from equation (11) to find the radius for the desired CDF value.
/// Returns scaled radius, meaning the result is to be scaled up by d.
#[inline(always)]
pub fn bssrdf_burley_inverse_cdf(xi: f32) -> f32 {
    if xi == 0.0 {
        return 0.0;
    }

    /* The substitution `x = exp(-r / 3)` turns the CDF into `x^3 + 3x = 4(1 - xi)`.
     * Its only real root is `x = 2 * sinh(asinh(2 * (1 - xi)) / 3)`.
     * The identity `asinh(y) = log(y + sqrt(y^2 + 1))`
     * avoids requiring an `asinh` implementation on every device. */
    let y = 2.0 - 2.0 * xi;
    let x = 2.0 * sinhf(logf(y + sqrtf(y * y + 1.0)) / 3.0);
    /* Keep rounding near the endpoints inside the sampled range. */
    clamp(-3.0 * logf(x), 0.0, BURLEY_TRUNCATE)
}

pub fn bssrdf_burley_sample(d: f32, xi: f32, r: &mut f32, h: &mut f32) {
    let Rm = BURLEY_TRUNCATE * d;
    let r_ = bssrdf_burley_inverse_cdf(xi * BURLEY_TRUNCATE_CDF) * d;

    *r = r_;

    /* h^2 + r^2 = Rm^2 */
    *h = safe_sqrtf(Rm * Rm - r_ * r_);
}

pub fn bssrdf_num_channels(radius: Spectrum) -> f32 {
    let mut channels = 0.0;
    for i in 0..SPECTRUM_CHANNELS {
        if radius[i] > 0.0 {
            channels += 1.0;
        }
    }
    channels
}

pub fn bssrdf_sample(radius: Spectrum, mut xi: f32, r: &mut f32, h: &mut f32) {
    let num_channels = bssrdf_num_channels(radius);

    /* Sample color channel and reuse random number. Only a subset of channels
     * may be used if their radius was too small to handle as BSSRDF. */
    xi *= num_channels;
    let mut sampled_radius = 0.0;

    let mut sum = 0.0;
    for i in 0..SPECTRUM_CHANNELS {
        let channel_radius = radius[i];
        if channel_radius > 0.0 {
            let next_sum = sum + 1.0;
            if xi < next_sum {
                xi -= sum;
                sampled_radius = channel_radius;
                break;
            }
            sum = next_sum;
        }
    }

    /* Sample BSSRDF. */
    bssrdf_burley_sample(sampled_radius, xi, r, h);
}

#[inline(always)]
pub fn bssrdf_eval(radius: Spectrum, r: f32) -> Spectrum {
    let mut result = zero_spectrum();
    for i in 0..SPECTRUM_CHANNELS {
        result[i] = bssrdf_burley_pdf(radius[i], r);
    }
    result
}

#[inline(always)]
pub fn bssrdf_pdf(radius: Spectrum, r: f32) -> f32 {
    let pdf = bssrdf_eval(radius, r);
    reduce_add(pdf) / bssrdf_num_channels(radius)
}

/* Setup */

/// The place of a new closure, as `closure_alloc`.
#[inline(always)]
pub fn bssrdf_alloc(sd: &mut ShaderData, weight: Spectrum) -> Option<usize> {
    let sample_weight = fabsf(average(weight));
    if sample_weight < CLOSURE_WEIGHT_CUTOFF {
        return None;
    }

    let bssrdf = closure_alloc(sd, CLOSURE_NONE_ID, weight)?;

    sd.closure[bssrdf].sample_weight = sample_weight;
    Some(bssrdf)
}

/// `bssrdf` is the place of the closure, whose `Bssrdf` is already filled in.
pub fn bssrdf_setup(sd: &mut ShaderData, bssrdf: usize, path_flag: u32, type_: ClosureType) -> i32 {
    let sc = &mut sd.closure[bssrdf];
    let mut data: Bssrdf = sc.get();

    /* Clamp anisotropy to avoid delta function. */
    if type_ == CLOSURE_BSSRDF_RANDOM_WALK_ID {
        data.anisotropy = clamp(data.anisotropy, -0.99, 0.99);
    } else {
        data.anisotropy = clamp(data.anisotropy, -0.99, 0.9);
    }

    data.ior = clamp(data.ior, 1.01, 3.8);

    let mut flag = 0;

    if type_ == CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID {
        /* CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID uses a fixed roughness. */
        data.alpha = 1.0;
    }

    /* Verify if the radii are large enough to sample without precision issues. */
    let mut bssrdf_channels = SPECTRUM_CHANNELS as i32;
    let mut diffuse_weight = zero_spectrum();

    if type_ == CLOSURE_BSSRDF_BURLEY_ID && (path_flag & PATH_RAY_DIFFUSE_ANCESTOR) != 0 {
        /* Fall back to diffuse after a diffuse ancestor for Christensen-Burley. Can't see it that
         * well and it adds considerable noise due to probabilities of continuing the path getting
         * lower and lower. The disk sampling must probe in directions where most of the time
         * nothing will be hit. */
        bssrdf_channels = 0;
        diffuse_weight = sc.weight;
    } else {
        for i in 0..SPECTRUM_CHANNELS {
            if data.radius[i] < BSSRDF_MIN_RADIUS {
                diffuse_weight[i] = sc.weight[i];
                sc.weight[i] = 0.0;
                data.radius[i] = 0.0;
                bssrdf_channels -= 1;
            }
        }
    }

    let N = sc.N;
    if bssrdf_channels < SPECTRUM_CHANNELS as i32 {
        /* Add diffuse BSDF if any radius too small. */
        bsdf_diffuse_setup(sd, N, diffuse_weight);
    }

    let sc = &mut sd.closure[bssrdf];
    /* Setup BSSRDF if radius is large enough. */
    if bssrdf_channels > 0 {
        sc.type_ = type_;
        sc.sample_weight = fabsf(average(sc.weight)) * bssrdf_channels as f32;

        bssrdf_setup_radius(&mut data, type_);

        flag |= SR_BSSRDF;
    } else {
        sc.type_ = CLOSURE_NONE_ID;
        sc.sample_weight = 0.0;
    }
    sc.set(&data);

    flag
}
