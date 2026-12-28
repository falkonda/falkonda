/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_util.h`.
//!
//! Left out: albedo and absorption coefficients of Principled Hair.

use core::ops::{Mul, MulAssign};

use render_math::*;

use crate::closure::closure_struct;
use crate::globals::KernelGlobals;
use crate::svm::types::THINFILM_THICKNESS_CUTOFF;
use crate::types::*;
use crate::util::lookup_table::*;

closure_struct! {
    ;
    pub struct FresnelThinFilm {
        pub thickness: f32,
        pub ior: f32,
        pub weight: f32,
    }
}

impl FresnelThinFilm {
    #[inline(always)]
    pub fn valid(&self) -> bool {
        self.thickness > THINFILM_THICKNESS_CUTOFF && self.weight > 0.0
    }
}

closure_struct! {
    ;
    /// `complex<Spectrum>`
    pub struct ComplexSpectrum {
        pub re: Spectrum,
        pub im: Spectrum,
    }
}

/// `complex<float>`
#[derive(Clone, Copy, Debug, Default)]
pub struct Complex {
    pub re: f32,
    pub im: f32,
}

impl MulAssign for Complex {
    #[inline(always)]
    fn mul_assign(&mut self, other: Complex) {
        let im = self.re * other.im + self.im * other.re;
        self.re = self.re * other.re - self.im * other.im;
        self.im = im;
    }
}

impl Mul<f32> for Complex {
    type Output = Complex;
    #[inline(always)]
    fn mul(self, other: f32) -> Complex {
        Complex { re: self.re * other, im: self.im * other }
    }
}

/// Compute fresnel reflectance for perpendicular (aka S-) and parallel (aka P-) polarized light.
/// If requested by the caller, r_cos_phi is set to the cosine of the phase shift on reflection.
/// Also returns the dot product of the refracted ray and the normal as `cos_theta_t`, as it is
/// used when computing the direction of the refracted ray.
pub fn fresnel_dielectric_polarized(
    mut cos_theta_i: f32,
    eta: f32,
    r_cos_theta_t: Option<&mut f32>,
    r_cos_phi: Option<&mut Float2>,
) -> Float2 {
    debug_assert!(!isnan_safe(cos_theta_i));

    /* Using Snell's law, calculate the squared cosine of the angle between the surface normal and
     * the transmitted ray. */
    let eta_cos_theta_t_sq = sqr(eta) - (1.0 - sqr(cos_theta_i));
    if eta_cos_theta_t_sq <= 0.0 {
        /* Total internal reflection. */
        if let Some(r_cos_phi) = r_cos_phi {
            /* The following code would compute the proper phase shift on TIR.
             * However, for the current user of this computation (the iridescence code),
             * this doesn't actually affect the result, so don't bother with the computation for now.
             *
             * `const float fac = sqrtf(1.0f - sqr(cosThetaI) - sqr(eta));`
             * `r_phi->x = -2.0f * atanf(fac / cosThetaI);`
             * `r_phi->y = -2.0f * atanf(fac / (cosThetaI * sqr(eta)));`
             */
            *r_cos_phi = one_float2();
        }
        return one_float2();
    }

    cos_theta_i = fabsf(cos_theta_i);
    /* Relative to the surface normal. */
    let cos_theta_t = -safe_sqrtf(eta_cos_theta_t_sq) / eta;

    if let Some(r_cos_theta_t) = r_cos_theta_t {
        *r_cos_theta_t = cos_theta_t;
    }

    /* Amplitudes of reflected waves. */
    let r_s = (cos_theta_i + eta * cos_theta_t) / (cos_theta_i - eta * cos_theta_t);
    let r_p = (cos_theta_t + eta * cos_theta_i) / (eta * cos_theta_i - cos_theta_t);

    if let Some(r_cos_phi) = r_cos_phi {
        *r_cos_phi = make_float2((2 * (r_s >= 0.0) as i32 - 1) as f32, (2 * (r_p >= 0.0) as i32 - 1) as f32);
    }

    /* Return squared amplitude to get the fraction of reflected energy. */
    make_float2(sqr(r_s), sqr(r_p))
}

/// Compute fresnel reflectance for unpolarized light.
#[inline(always)]
pub fn fresnel_dielectric(cos_theta_i: f32, eta: f32, r_cos_theta_t: Option<&mut f32>) -> f32 {
    average(fresnel_dielectric_polarized(cos_theta_i, eta, r_cos_theta_t, None))
}

/// Refract the incident ray, given the cosine of the refraction angle and the relative refractive
/// index of the incoming medium w.r.t. the outgoing medium.
#[inline(always)]
pub fn refract_angle(incident: Float3, normal: Float3, cos_theta_t: f32, inv_eta: f32) -> Float3 {
    (inv_eta * dot(normal, incident) + cos_theta_t) * normal - inv_eta * incident
}

/// Compute fresnel reflectance without explicitly computing the refracted direction.
pub fn fresnel_dielectric_cos(cosi: f32, eta: f32) -> f32 {
    let c = fabsf(cosi);
    let mut g = eta * eta - 1.0 + c * c;
    if g > 0.0 {
        g = sqrtf(g);
        let A = (g - c) / (g + c);
        let B = (c * (g + c) - 1.0) / (c * (g - c) + 1.0);
        return 0.5 * A * A * (1.0 + B * B);
    }
    1.0 /* TIR(no refracted component) */
}

/// Approximates the average single-scattering Fresnel for a given IOR.
/// This is defined as the integral over 0...1 of 2*cosI * F(cosI, eta) d_cosI, with F being
/// the real dielectric Fresnel.
/// The implementation here uses a numerical fit from "Revisiting Physically Based Shading
/// at Imageworks" by Christopher Kulla and Alejandro Conty.
#[inline(always)]
pub fn fresnel_dielectric_Fss(eta: f32) -> f32 {
    if eta < 1.0 {
        return 0.997118 + eta * (0.1014 - eta * (0.965241 + eta * 0.130607));
    }
    (eta - 1.0) / (4.08567 + 1.00071 * eta)
}

/// Computes the average single-scattering Fresnel for the F82 metallic model.
#[inline(always)]
pub fn fresnel_f82_Fss(F0: Spectrum, B: Spectrum) -> Spectrum {
    mix(F0, one_spectrum(), 1.0f32 / 21.0) - B * (1.0f32 / 126.0)
}

/// Precompute the B term for the F82 metallic model, given a tint factor.
#[inline(always)]
pub fn fresnel_f82tint_B(F0: Spectrum, tint: Spectrum) -> Spectrum {
    /* In the classic F82 model, the F82 input directly determines the value of the Fresnel
     * model at ~82°, similar to F0 and F90.
     * With F82-Tint, on the other hand, the value at 82° is the value of the classic Schlick
     * model multiplied by the tint input.
     * Therefore, the factor follows by setting F82Tint(cosI) = FSchlick(cosI) - b*cosI*(1-cosI)^6
     * and F82Tint(acos(1/7)) = FSchlick(acos(1/7)) * f82_tint and solving for b. */
    let f = 6.0f32 / 7.0;
    let f5 = sqr(sqr(f)) * f;
    let F_schlick = mix(F0, one_spectrum(), f5);
    F_schlick * (7.0 / (f5 * f)) * (one_spectrum() - tint)
}

/// `fresnel_f82_B(Spectrum, Spectrum)`: precompute the B term for the F82 metallic model, given the F82 value.
#[inline(always)]
pub fn fresnel_f82_B(F0: Spectrum, F82: Spectrum) -> Spectrum {
    let f = 6.0f32 / 7.0;
    let f5 = sqr(sqr(f)) * f;
    let F_schlick = mix(F0, one_spectrum(), f5);
    (7.0 / (f5 * f)) * (F_schlick - F82)
}

/// `fresnel_f82_B(float, float)`
#[inline(always)]
pub fn fresnel_f82_B_float(F0: f32, F82: f32) -> f32 {
    let f = 6.0f32 / 7.0;
    let f5 = sqr(sqr(f)) * f;
    let F_schlick = mix(F0, 1.0, f5);
    (7.0 / (f5 * f)) * (F_schlick - F82)
}

/// `fresnel_f82(float, Spectrum, Spectrum)`: evaluate the F82 metallic model for the given parameters.
#[inline(always)]
pub fn fresnel_f82(cosi: f32, F0: Spectrum, B: Spectrum) -> Spectrum {
    let s = saturatef(1.0 - cosi);
    let s5 = sqr(sqr(s)) * s;
    let F_schlick = mix(F0, one_spectrum(), s5);
    saturate(F_schlick - B * cosi * s5 * s)
}

/// `fresnel_f82(float, float, float)`
#[inline(always)]
pub fn fresnel_f82_float(cosi: f32, F0: f32, B: f32) -> f32 {
    let s = saturatef(1.0 - cosi);
    let s5 = sqr(sqr(s)) * s;
    let F_schlick = mix(F0, 1.0, s5);
    clamp(F_schlick - B * cosi * s5 * s, 0.0, 1.0)
}

/// Evaluates the Fresnel equations at a dielectric-conductor interface, calculating reflectances
/// and phase shifts due to reflection if requested. The phase shifts phi_s and phi_p are returned
/// as phasor_s = exp(i * phi_s) and phasor_p = exp(i * phi_p).
/// This code is based on equations from section 14.4.1 of Principles of Optics 7th ed. by Born and
/// Wolf, but uses `n + ik` instead of `n(1 + ik)` for IOR. The phase shifts are calculated so that
/// phi_p = phi_s at 90 degree incidence to match fresnel_dielectric_polarized.
///
/// `r_phasor` gets `phasor_s` and `phasor_p`: the original has two pointers, always both or none.
#[inline(always)]
pub fn fresnel_conductor_polarized(
    cosi: f32,
    ambient_ior: f32,
    conductor_ior: Complex,
    F82: f32,
    r_R_s: &mut f32,
    r_R_p: &mut f32,
    r_phasor: Option<(&mut Complex, &mut Complex)>,
) {
    let eta1 = ambient_ior;
    let eta2 = conductor_ior.re;
    let k2 = conductor_ior.im;

    let eta1_sq = sqr(eta1);
    let eta2_sq = sqr(eta2);
    let k2_sq = sqr(k2);
    let two_eta2_k2 = 2.0 * eta2 * k2;

    let t1 = eta2_sq - k2_sq - eta1_sq * (1.0 - sqr(cosi));
    let t2 = sqrtf(sqr(t1) + sqr(two_eta2_k2));

    let u_sq = max(0.5 * (t2 + t1), 0.0);
    let v_sq = max(0.5 * (t2 - t1), 0.0);
    let u = sqrtf(u_sq);
    let v = sqrtf(v_sq);

    if F82 >= 0.0 {
        /* Calculate reflectance using the F82 model if the caller requested it. */
        /* Scale n and k by the film ior, and recompute F0. */
        let n = eta2 / eta1;
        let k_sq = sqr(k2 / eta1);
        let F0 = (sqr(n - 1.0) + k_sq) / (sqr(n + 1.0) + k_sq);
        *r_R_s = fresnel_f82_float(cosi, F0, fresnel_f82_B_float(F0, F82));
        *r_R_p = *r_R_s;
    } else {
        *r_R_s = safe_divide(sqr(eta1 * cosi - u) + v_sq, sqr(eta1 * cosi + u) + v_sq);

        let t3 = (eta2_sq - k2_sq) * cosi;
        let t4 = two_eta2_k2 * cosi;
        *r_R_p = safe_divide(sqr(t3 - eta1 * u) + sqr(t4 - eta1 * v), sqr(t3 + eta1 * u) + sqr(t4 + eta1 * v));
    }

    if let Some((r_phasor_s, r_phasor_p)) = r_phasor {
        let re_s = -u_sq - v_sq + sqr(eta1 * cosi);
        let im_s = -2.0 * eta1 * cosi * v;
        let mag_s = sqrtf(sqr(re_s) + sqr(im_s));
        r_phasor_s.re = if mag_s == 0.0 { 1.0 } else { re_s / mag_s };
        r_phasor_s.im = if mag_s == 0.0 { 0.0 } else { im_s / mag_s };

        let re_p = sqr((eta2_sq + k2_sq) * cosi) - eta1_sq * (u_sq + v_sq);
        let im_p = 2.0 * eta1 * cosi * (two_eta2_k2 * u - (eta2_sq - k2_sq) * v);
        let mag_p = sqrtf(sqr(re_p) + sqr(im_p));
        r_phasor_p.re = if mag_p == 0.0 { 1.0 } else { re_p / mag_p };
        r_phasor_p.im = if mag_p == 0.0 { 0.0 } else { im_p / mag_p };
    }
}

/// Calculates Fresnel reflectance at a dielectric-conductor interface given the relative IOR.
pub fn fresnel_conductor(cosi: f32, ior: ComplexSpectrum) -> Spectrum {
    let mut R_s = zero_float3();
    let mut R_p = zero_float3();
    for i in 0..SPECTRUM_CHANNELS {
        let (mut s, mut p) = (0.0, 0.0);
        fresnel_conductor_polarized(cosi, 1.0, Complex { re: ior.re[i], im: ior.im[i] }, -1.0, &mut s, &mut p, None);
        R_s[i] = s;
        R_p[i] = p;
    }
    (R_s + R_p) * 0.5
}

/// Approximates the average single-scattering Fresnel for a physical conductor.
#[inline(always)]
pub fn fresnel_conductor_Fss(ior: ComplexSpectrum) -> Spectrum {
    /* In order to estimate Fss of the conductor, we fit the F82 model to it based on the
     * value at 0° and ~82° and then use the analytic expression for its Fss. */
    let F0 = fresnel_conductor(1.0, ior);
    let F82 = fresnel_conductor(1.0 / 7.0, ior);
    saturate(fresnel_f82_Fss(F0, fresnel_f82_B(F0, F82)))
}

pub fn ior_from_F0(f0: f32) -> f32 {
    let sqrt_f0 = sqrtf(clamp(f0, 0.0, 0.99));
    (1.0 + sqrt_f0) / (1.0 - sqrt_f0)
}

pub fn F0_from_ior(ior: f32) -> f32 {
    sqr((ior - 1.0) / (ior + 1.0))
}

pub fn schlick_fresnel(u: f32) -> f32 {
    let m = clamp(1.0 - u, 0.0, 1.0);
    let m2 = m * m;
    m2 * m2 * m /* pow(m, 5) */
}

/// Calculate the fresnel color, which is a blend between white and the F0 color
#[inline(always)]
pub fn interpolate_fresnel_color(L: Float3, H: Float3, ior: f32, F0: Spectrum) -> Spectrum {
    /* Compute the real Fresnel term and remap it from real_F0..1 to F0..1.
     * The reason why we use this remapping instead of directly doing the
     * Schlick approximation mix(F0, 1.0, (1.0-cosLH)^5) is that for cases
     * with similar IORs (e.g. ice in water), the relative IOR can be close
     * enough to 1.0 that the Schlick approximation becomes inaccurate. */
    let real_F = fresnel_dielectric_cos(dot(L, H), ior);
    let real_F0 = fresnel_dielectric_cos(1.0, ior);

    mix(F0, one_spectrum(), inverse_lerp(real_F0, 1.0, real_F))
}

/// If the shading normal results in specular reflection in the lower hemisphere, raise the shading
/// normal towards the geometry normal so that the specular reflection is just above the surface.
/// Only used for glossy materials.
pub fn ensure_valid_specular_reflection(Ng: Float3, I: Float3, N: Float3) -> Float3 {
    let R = (2.0 * dot(N, I)) * N - I;

    let Iz = dot(I, Ng);
    debug_assert!(Iz >= 0.0);

    /* Reflection rays may always be at least as shallow as the incoming ray. */
    let threshold = min(0.9 * Iz, 0.01);
    if dot(Ng, R) >= threshold {
        return N;
    }

    /* Form coordinate system with Ng as the Z axis and N inside the X-Z-plane.
     * The X axis is found by normalizing the component of N that's orthogonal to Ng.
     * The Y axis isn't actually needed.
     */
    let X = safe_normalize_fallback(N - dot(N, Ng) * Ng, N);

    /* Calculate N.z and N.x in the local coordinate system.
     *
     * The goal of this computation is to find a N' that is rotated towards Ng just enough
     * to lift R' above the threshold (here called t), therefore dot(R', Ng) = t.
     *
     * According to the standard reflection equation,
     * this means that we want dot(2*dot(N', I)*N' - I, Ng) = t.
     *
     * Since the Z axis of our local coordinate system is Ng, dot(x, Ng) is just x.z, so we get
     * 2*dot(N', I)*N'.z - I.z = t.
     *
     * The rotation is simple to express in the coordinate system we formed -
     * since N lies in the X-Z-plane, we know that N' will also lie in the X-Z-plane,
     * so N'.y = 0 and therefore dot(N', I) = N'.x*I.x + N'.z*I.z .
     *
     * Furthermore, we want N' to be normalized, so N'.x = sqrt(1 - N'.z^2).
     *
     * With these simplifications, we get the equation
     * 2*(sqrt(1 - N'.z^2)*I.x + N'.z*I.z)*N'.z - I.z = t,
     * or
     * 2*sqrt(1 - N'.z^2)*I.x*N'.z = t + I.z * (1 - 2*N'.z^2),
     * after rearranging terms.
     * Raise both sides to the power of two and substitute terms with
     * a = I.x^2 + I.z^2,
     * b = 2*(a + Iz*t),
     * c = (Iz + t)^2,
     * we obtain
     * 4*a*N'.z^4 - 2*b*N'.z^2 + c = 0.
     *
     * The only unknown here is N'.z, so we can solve for that.
     *
     * The equation has four solutions in general, two can immediately be discarded because they're
     * negative so N' would lie in the lower hemisphere; one solves
     * 2*sqrt(1 - N'.z^2)*I.x*N'.z = -(t + I.z * (1 - 2*N'.z^2))
     * instead of the original equation (before squaring both sides).
     * Therefore only one root is valid.
     */

    let Ix = dot(I, X);

    let a = sqr(Ix) + sqr(Iz);
    let b = 2.0 * (a + Iz * threshold);
    let c = sqr(threshold + Iz);

    /* In order that the root formula solves 2*sqrt(1 - N'.z^2)*I.x*N'.z = t + I.z - 2*I.z*N'.z^2,
     * Ix and (t + I.z * (1 - 2*N'.z^2)) must have the same sign (the rest terms are non-negative by
     * definition). */
    let Nz2 = if Ix < 0.0 {
        0.25 * (b + safe_sqrtf(sqr(b) - 4.0 * a * c)) / a
    } else {
        0.25 * (b - safe_sqrtf(sqr(b) - 4.0 * a * c)) / a
    };

    let Nx = safe_sqrtf(1.0 - Nz2);
    let Nz = safe_sqrtf(Nz2);

    Nx * X + Nz * Ng
}

/// Do not call `ensure_valid_specular_reflection` if the primitive type is curve or if the geometry
/// normal and the shading normal is the same.
pub fn maybe_ensure_valid_specular_reflection(sd: &ShaderData, N: Float3) -> Float3 {
    if (sd.shader_flag & SD_USE_BUMP_MAP_CORRECTION) == 0 {
        return N;
    }
    if (sd.type_ & PRIMITIVE_CURVE as i32) != 0 || isequal(sd.Ng, N) {
        return N;
    }
    ensure_valid_specular_reflection(sd.Ng, sd.wi, N)
}

/// Computes the weight for base closure(s) which are layered under another closure.
/// layer_albedo is an estimate of the top layer's reflectivity, while weight is the closure weight
/// of the entire base+top combination.
#[inline(always)]
pub fn closure_layering_weight(layer_albedo: Spectrum, weight: Spectrum) -> Spectrum {
    clamp(weight - layer_albedo, zero_spectrum(), weight)
}

/* ******** Thin-film iridescence implementation ********
 *
 * Based on "A Practical Extension to Microfacet Theory for the Modeling of Varying Iridescence"
 * by Laurent Belcour and Pascal Barla.
 * https://belcour.github.io/blog/research/publication/2017/05/01/brdf-thin-film.html.
 */

/// Evaluate the sensitivity functions for the Fourier-space spectral integration.
#[inline(always)]
fn iridescence_lookup_sensitivity_channel(kg: &KernelGlobals, channel: i32, OPD: f32) -> Complex {
    /* The LUT covers 0 to 60 um. */
    let x = M_2PI_F * OPD / 60000.0;
    let size = THIN_FILM_TABLE_SIZE as i32;
    let base = kg.data.tables.thin_film_table;
    Complex {
        re: lookup_table_read(kg, x, base + channel * size, size),
        im: lookup_table_read(kg, x, base + (channel + 3) * size, size),
    }
}

#[inline(always)]
fn iridescence_airy_summation_channel(
    kg: &KernelGlobals,
    channel: i32,
    R12: f32,
    R23: f32,
    OPD: f32,
    phasor: Complex,
) -> f32 {
    let T121 = 1.0 - R12;
    let R123 = R12 * R23;
    let r123 = sqrtf(R123);
    let Rs = sqr(T121) * R23 / (1.0 - R123);

    /* Initialize complex number for exp(i * phi)^m, equivalent to {cos(m * phi), sin(m * phi)} as
     * used in equation 10. */
    let mut accumulator = phasor;

    /* Perform summation over path order differences (equation 10). */
    let mut R = Rs + R12; /* C0 */
    let mut Cm = Rs - T121;

    /* Truncate after m=3, higher differences have barely any impact. */
    for m in 1..4 {
        Cm *= r123;
        let S = iridescence_lookup_sensitivity_channel(kg, channel, m as f32 * OPD);
        R += Cm * 2.0 * (accumulator.re * S.re + accumulator.im * S.im);
        accumulator *= phasor;
    }
    R
}

/// `r_cos_theta_3` stays as it is for a conductor and where all light is reflected.
#[inline(never)]
pub fn fresnel_iridescence_channel<const CONDUCTIVE: bool>(
    kg: &KernelGlobals,
    channel: i32,
    ambient_ior: f32,
    thin_film_thickness: f32,
    mut film_ior: f32,
    substrate_n: f32,
    substrate_k: f32,
    F82: f32,
    cos_theta_1: f32,
    r_cos_theta_3: Option<&mut f32>,
) -> f32 {
    /* For films below 1nm, the wave-optic-based Airy summation approach no longer applies,
     * so blend towards the case without coating. */
    if thin_film_thickness < 1.0 {
        film_ior = mix(ambient_ior, film_ior, smoothstep(0.0, 1.0, thin_film_thickness));
    }

    let mut cos_theta_2 = 0.0;
    /* The real component of exp(i * phi12), equivalent to cos(phi12). */
    let mut phasor12_real = zero_float2();

    /* Compute reflection at the top interface (ambient to film). */
    let R12 = fresnel_dielectric_polarized(
        cos_theta_1,
        film_ior / ambient_ior,
        Some(&mut cos_theta_2),
        Some(&mut phasor12_real),
    );
    if isequal(R12, one_float2()) {
        /* TIR at the top interface. */
        return 1.0;
    }

    /* Compute reflection at the bottom interface (film to substrate). */
    let mut R23_s = 0.0;
    let mut R23_p = 0.0;
    let mut phasor23_s = Complex::default();
    let mut phasor23_p = Complex::default();
    if CONDUCTIVE {
        /* Material is a conductor. */
        fresnel_conductor_polarized(
            -cos_theta_2,
            film_ior,
            Complex { re: substrate_n, im: substrate_k },
            F82,
            &mut R23_s,
            &mut R23_p,
            Some((&mut phasor23_s, &mut phasor23_p)),
        );
    } else {
        /* Material is a dielectric. */
        let mut phasor23_real = zero_float2();
        let R23 = fresnel_dielectric_polarized(
            -cos_theta_2,
            substrate_n / film_ior,
            r_cos_theta_3,
            Some(&mut phasor23_real),
        );
        if isequal(R23, one_float2()) {
            /* TIR at the bottom interface.
             * All the Airy summation math still simplifies to 1.0 in this case. */
            return 1.0;
        }

        R23_s = R23.x;
        R23_p = R23.y;
        phasor23_s = Complex { re: phasor23_real.x, im: 0.0 };
        phasor23_p = Complex { re: phasor23_real.y, im: 0.0 };
    }

    /* Compute optical path difference inside the thin film. */
    let OPD = -2.0 * film_ior * thin_film_thickness * cos_theta_2;

    /* Compute full phase shifts due to reflection, as a complex number exp(i * (phi23 + phi21)).
     * This complex form avoids the atan2 and cos calls needed to directly get the phase shift. */
    let phasor_s = phasor23_s * -phasor12_real.x;
    let R_s = iridescence_airy_summation_channel(kg, channel, R12.x, R23_s, OPD, phasor_s);

    /* Perform Airy summation and average the polarizations. */
    let phasor_p = phasor23_p * -phasor12_real.y;
    let R_p = iridescence_airy_summation_channel(kg, channel, R12.y, R23_p, OPD, phasor_p);

    saturatef(0.5 * (R_s + R_p))
}
