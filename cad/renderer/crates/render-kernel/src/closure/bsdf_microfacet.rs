/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_microfacet.h`.
//!
//! `MicrofacetBsdf::fresnel` is the slot with the extra data, `sd.extra::<FresnelConductor>(bsdf.fresnel)` and so on, or
//! `FRESNEL_NONE` where the original has a null pointer.

use core::ops::{Mul, MulAssign};

use render_math::*;

use crate::closure::alloc::*;
use crate::closure::bsdf_transparent::bsdf_transparent_setup;
use crate::closure::bsdf_util::*;
use crate::closure::{ClosureWords, closure_struct};
use crate::constants::*;
use crate::globals::KernelGlobals;
use crate::sample::mapping::*;
use crate::svm::types::*;
use crate::types::*;
use crate::util::colorspace::sample_wavelength;
use crate::util::lookup_table::*;

/// Values for `const M_TYPE: i32`.
pub enum MicrofacetType {}

impl MicrofacetType {
    pub const BECKMANN: i32 = 0;
    pub const GGX: i32 = 1;
}

pub enum MicrofacetFresnel {}

impl MicrofacetFresnel {
    pub const NONE: i32 = 0;
    pub const DIELECTRIC: i32 = 1 << 0;
    /// used by the OSL MaterialX closures
    pub const DIELECTRIC_TINT: i32 = 1 << 1;
    pub const CONDUCTOR: i32 = 1 << 2;
    pub const GENERALIZED_SCHLICK: i32 = 1 << 3;
    pub const F82_TINT: i32 = 1 << 4;

    pub const SUPPORT_THIN_FILM: i32 =
        Self::DIELECTRIC_TINT | Self::CONDUCTOR | Self::GENERALIZED_SCHLICK | Self::F82_TINT;
}

pub const FRESNEL_NONE: i32 = -1;

closure_struct! {
    ;
    #[derive(Default)]
    pub struct FresnelCoeff {
        pub reflectance: Spectrum,
        pub transmittance: Spectrum,
    }
}

impl FresnelCoeff {
    /// `FresnelCoeff(bool reflective, bool refractive)`
    #[inline(always)]
    pub fn new(reflective: bool, refractive: bool) -> Self {
        FresnelCoeff {
            reflectance: if reflective { one_spectrum() } else { zero_spectrum() },
            transmittance: if refractive { one_spectrum() } else { zero_spectrum() },
        }
    }

    #[inline(always)]
    pub fn sum(&self) -> Spectrum {
        self.reflectance + self.transmittance
    }
}

impl Mul for FresnelCoeff {
    type Output = Self;
    #[inline(always)]
    fn mul(self, other: Self) -> Self {
        FresnelCoeff {
            reflectance: self.reflectance * other.reflectance,
            transmittance: self.transmittance * other.transmittance,
        }
    }
}

/// `operator*(T reflectance)`: the rest is transmitted.
impl Mul<f32> for FresnelCoeff {
    type Output = Self;
    #[inline(always)]
    fn mul(self, reflectance: f32) -> Self {
        FresnelCoeff {
            reflectance: self.reflectance * reflectance,
            transmittance: self.transmittance * (1.0 - reflectance),
        }
    }
}

impl Mul<Spectrum> for FresnelCoeff {
    type Output = Self;
    #[inline(always)]
    fn mul(self, reflectance: Spectrum) -> Self {
        FresnelCoeff {
            reflectance: self.reflectance * reflectance,
            transmittance: self.transmittance * (1.0 - reflectance),
        }
    }
}

impl<T> MulAssign<T> for FresnelCoeff
where
    Self: Mul<T, Output = Self>,
{
    #[inline(always)]
    fn mul_assign(&mut self, other: T) {
        *self = *self * other;
    }
}

/// `iszero(FresnelCoeff)`
#[inline(always)]
pub fn iszero(coeff: &FresnelCoeff) -> bool {
    is_zero(coeff.reflectance) && is_zero(coeff.transmittance)
}

closure_struct! {
    ClosureExtra;
    pub struct FresnelDielectricTint {
        pub thin_film: FresnelThinFilm,
        pub tint: FresnelCoeff,
    }
}

closure_struct! {
    ClosureExtra;
    pub struct FresnelConductor {
        pub thin_film: FresnelThinFilm,
        pub ior: ComplexSpectrum,
    }
}

closure_struct! {
    ClosureExtra;
    pub struct FresnelGeneralizedSchlick {
        pub thin_film: FresnelThinFilm,
        pub tint: FresnelCoeff,
        /// Reflectivity at perpendicular (F0) and glancing (F90) angles.
        pub f0: Spectrum,
        pub f90: Spectrum,
        /// Negative exponent signals a special case where the real Fresnel is remapped to F0...F90.
        pub exponent: f32,
    }
}

closure_struct! {
    ClosureExtra;
    /// F82-Tint model ("Novel aspects of the Adobe Standard Material", Kutz et al.): Schlick Fresnel
    /// plus a cosI*(1-cosI)^6 term that modulates reflectivity around acos(1/7) (~82°).
    pub struct FresnelF82Tint {
        pub thin_film: FresnelThinFilm,
        /// Perpendicular reflectivity.
        pub f0: Spectrum,
        /// Precomputed (1-cos)^6 factor for edge tint.
        pub b: Spectrum,
    }
}

closure_struct! {
    ClosureData;
    pub struct MicrofacetBsdf {
        pub alpha_x: f32,
        pub alpha_y: f32,
        pub ior: f32,
        /// Used to account for missing energy due to the single-scattering microfacet model.
        /// This could be included in bsdf->weight as well, but there it would mess up the color
        /// channels.
        /// Note that this is currently only used by GGX.
        pub energy_scale: f32,
        /// Fresnel model to apply, as well as the extra data for it.
        /// For NONE and DIELECTRIC, no extra storage is needed, so the index is FRESNEL_NONE for them.
        pub fresnel_type: i32,
        pub fresnel: i32,
        pub T: Float3,
    }
}

/// The original passes a `MicrofacetFresnel` and a `const void *` to the data that belongs to it.
#[derive(Clone, Copy, Debug)]
pub enum Fresnel {
    None,
    Dielectric,
    DielectricTint(FresnelDielectricTint),
    Conductor(FresnelConductor),
    GeneralizedSchlick(FresnelGeneralizedSchlick),
    F82Tint(FresnelF82Tint),
}

impl Fresnel {
    /// The Fresnel model of a closure with its extra data.
    #[inline(always)]
    pub fn from_bsdf(sd: &ShaderData, bsdf: &MicrofacetBsdf) -> Self {
        match bsdf.fresnel_type {
            MicrofacetFresnel::DIELECTRIC => Fresnel::Dielectric,
            MicrofacetFresnel::DIELECTRIC_TINT => Fresnel::DielectricTint(sd.extra(bsdf.fresnel)),
            MicrofacetFresnel::CONDUCTOR => Fresnel::Conductor(sd.extra(bsdf.fresnel)),
            MicrofacetFresnel::GENERALIZED_SCHLICK => Fresnel::GeneralizedSchlick(sd.extra(bsdf.fresnel)),
            MicrofacetFresnel::F82_TINT => Fresnel::F82Tint(sd.extra(bsdf.fresnel)),
            _ => Fresnel::None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Coat {
    pub tint: Spectrum,
    pub ior: f32,
    pub N: Float3,
    pub roughness: f32,
    pub weight: f32,
    pub darkening: f32,
    pub T: Float3,
    pub anisotropy: f32,
}

impl Fresnel {
    /// The thin film that the models with extra data begin with.
    #[inline(always)]
    fn thin_film(&self) -> Option<&FresnelThinFilm> {
        match self {
            Fresnel::None | Fresnel::Dielectric => None,
            Fresnel::DielectricTint(fresnel) => Some(&fresnel.thin_film),
            Fresnel::Conductor(fresnel) => Some(&fresnel.thin_film),
            Fresnel::GeneralizedSchlick(fresnel) => Some(&fresnel.thin_film),
            Fresnel::F82Tint(fresnel) => Some(&fresnel.thin_film),
        }
    }
}

/* -------------------------------------------------------------------- */
/* GGX LUT Index Mapping Functions
 *
 * This section contains functions to map from GGX alphas, IOR, and mu to the indices of
 * 2D and 3D LUTs (e.g., for multi-scatter GGX energy compensation or scattering albedos). */

#[inline(always)]
pub fn alpha_to_roughness_index(alpha_x: f32, alpha_y: f32) -> f32 {
    sqrtf(sqrtf(alpha_x * alpha_y))
}

#[inline(always)]
pub fn ior_to_z_index(ior: f32) -> f32 {
    sqrtf(fabsf((ior - 1.0) / (ior + 1.0)))
}

#[inline(always)]
pub fn mu_to_y_index(mu: f32) -> f32 {
    safe_sqrtf(mu)
}

#[inline(always)]
pub fn adjust_thin_film_ior_at_backface(film_ior: &mut f32, inv_bulk_ior: f32) {
    /* The IOR configuration at the backface is
     *
     * bulk_ior
     * ------------
     * film_ior
     * ------------
     * 1
     *
     * this is equivalent to
     *
     * 1
     * ------------
     * film_ior / bulk_ior
     * ------------
     * 1 / bulk_ior
     *
     * Therefore, we divide `film_ior` by `bulk_ior` to have the correct configuration. */

    *film_ior *= inv_bulk_ior;
}

#[inline(always)]
pub fn generalized_schlick_setup(
    ior: f32,
    reflective_caustics: bool,
    refractive_caustics: bool,
    reflection_tint: Spectrum,
    transmission_tint: Spectrum,
    thinfilm: FresnelThinFilm,
) -> FresnelGeneralizedSchlick {
    let mut tint = FresnelCoeff::new(reflective_caustics, refractive_caustics);
    tint.transmittance *= transmission_tint;
    FresnelGeneralizedSchlick {
        thin_film: thinfilm,
        tint,
        f0: F0_from_ior(ior) * reflection_tint,
        f90: one_spectrum(),
        exponent: -ior,
    }
}

/// Beckmann VNDF importance sampling algorithm from:
/// Importance Sampling Microfacet-Based BSDFs using the Distribution of Visible Normals.
/// Eric Heitz and Eugene d'Eon, EGSR 2014.
/// <https://hal.inria.fr/hal-00996995v2/document>
#[inline(always)]
pub fn microfacet_beckmann_sample_vndf(wi: Float3, alpha_x: f32, alpha_y: f32, rand: Float2) -> Float3 {
    /* 1. stretch wi */
    let mut wi_ = make_float3(alpha_x * wi.x, alpha_y * wi.y, wi.z);
    wi_ = normalize(wi_);

    /* 2. sample P22_{wi}(x_slope, y_slope, 1, 1) */
    let mut slope;
    let mut cos_phi_i = 1.0;
    let mut sin_phi_i = 0.0;

    if wi_.z >= 0.99999 {
        /* Special case (normal incidence). */
        let r = sqrtf(-logf(rand.x));
        let phi = M_2PI_F * rand.y;
        slope = polar_to_cartesian(r, phi);
    } else {
        /* Precomputations. */
        let cos_theta_i = wi_.z;
        let sin_theta_i = sin_from_cos(cos_theta_i);
        let tan_theta_i = sin_theta_i / cos_theta_i;
        let cot_theta_i = 1.0 / tan_theta_i;
        let erf_a = fast_erff(cot_theta_i);
        let exp_a2 = expf(-cot_theta_i * cot_theta_i);
        const SQRT_PI_INV: f32 = 0.56418958354;

        let invlen = 1.0 / sin_theta_i;
        cos_phi_i = wi_.x * invlen;
        sin_phi_i = wi_.y * invlen;

        /* Based on paper from Wenzel Jakob
         * An Improved Visible Normal Sampling Routine for the Beckmann Distribution
         *
         * http://www.mitsuba-renderer.org/~wenzel/files/visnormal.pdf
         *
         * Reformulation from OpenShadingLanguage which avoids using inverse
         * trigonometric functions.
         */

        /* Sample slope X.
         *
         * Compute a coarse approximation using the approximation:
         * `exp(-ierf(x)^2) ~= 1 - x * x`
         * `solve y = 1 + b + K * (1 - b * b)`
         */
        let K = tan_theta_i * SQRT_PI_INV;
        let y_approx = rand.x * (1.0 + erf_a + K * (1.0 - erf_a * erf_a));
        let y_exact = rand.x * (1.0 + erf_a + K * exp_a2);
        let b = if K > 0.0 { (0.5 - sqrtf(K * (K - y_approx + 1.0) + 0.25)) / K } else { y_approx - 1.0 };

        let mut inv_erf = fast_ierff(b);
        let mut begin = make_float2(-1.0, -y_exact);
        let mut end = make_float2(erf_a, 1.0 + erf_a + K * exp_a2 - y_exact);
        let mut current = make_float2(b, 1.0 + b + K * expf(-sqr(inv_erf)) - y_exact);

        /* Find root in a monotonic interval using newton method, under given precision and maximal
         * iterations. Falls back to bisection if newton step produces results outside of the valid
         * interval. */
        let precision = 1e-6;
        let max_iter = 3;
        let mut iter = 0;
        while fabsf(current.y) > precision && iter < max_iter {
            iter += 1;
            if signf(begin.y) == signf(current.y) {
                begin.x = current.x;
                begin.y = current.y;
            } else {
                end.x = current.x;
            }
            let newton_x = current.x - current.y / (1.0 - inv_erf * tan_theta_i);
            current.x = if newton_x >= begin.x && newton_x <= end.x { newton_x } else { 0.5 * (begin.x + end.x) };
            inv_erf = fast_ierff(current.x);
            current.y = 1.0 + current.x + K * expf(-sqr(inv_erf)) - y_exact;
        }

        slope = make_float2(inv_erf, fast_ierff(2.0 * rand.y - 1.0));
    }

    /* 3. rotate */
    slope = make_float2(cos_phi_i * slope.x - sin_phi_i * slope.y, sin_phi_i * slope.x + cos_phi_i * slope.y);

    /* 4. unstretch */
    slope *= make_float2(alpha_x, alpha_y);

    /* 5. compute normal */
    normalize(make_float3(-slope.x, -slope.y, 1.0))
}

/// GGX VNDF importance sampling algorithm from:
/// Sampling the GGX Distribution of Visible Normals.
/// Eric Heitz, JCGT Vol. 7, No. 4, 2018.
/// <https://jcgt.org/published/0007/04/01/>
#[inline(always)]
pub fn microfacet_ggx_sample_vndf(wi: Float3, alpha_x: f32, alpha_y: f32, rand: Float2) -> Float3 {
    /* Section 3.2: Transforming the view direction to the hemisphere configuration. */
    let wi_ = normalize(make_float3(alpha_x * wi.x, alpha_y * wi.y, wi.z));

    /* Section 4.1: Orthonormal basis. */
    let lensq = sqr(wi_.x) + sqr(wi_.y);
    let T1;
    let T2;
    if lensq > 1e-7 {
        T1 = make_float3(-wi_.y, wi_.x, 0.0) * inversesqrtf(lensq);
        T2 = cross(wi_, T1);
    } else {
        /* Normal incidence, any basis is fine. */
        T1 = make_float3(1.0, 0.0, 0.0);
        T2 = make_float3(0.0, 1.0, 0.0);
    }

    /* Section 4.2: Parameterization of the projected area. */
    let mut t = sample_uniform_disk(rand);
    t.y = mix(safe_sqrtf(1.0 - sqr(t.x)), t.y, 0.5 * (1.0 + wi_.z));

    /* Section 4.3: Reprojection onto hemisphere. */
    let H_ = to_global(disk_to_hemisphere(t), T1, T2, wi_);

    /* Section 3.4: Transforming the normal back to the ellipsoid configuration. */
    normalize(make_float3(alpha_x * H_.x, alpha_y * H_.y, max(0.0, H_.z)))
}

/// Calculate ior of potentially dispersive materials, using Cauchy empirical formula. Input ior is
/// the ior at the Fraunhofer d spectral line, after applying backface flipping.
#[inline(always)]
pub fn bsdf_glass_ior(sd: &mut ShaderData, mut ior: f32, inv_abbe: f32) -> f32 {
    if (sd.shader_flag & SD_REQUIRES_WAVELENGTH) == 0 || (inv_abbe == 0.0) {
        return ior;
    }

    let backfacing = (sd.runtime_flag & SR_BACKFACING) != 0;

    sd.runtime_flag |= SR_BSDF_HAS_DISPERSION;
    ior = if backfacing { 1.0 / ior } else { ior };

    /* Wavelengths of the Fraunhofer spectral lines in um. */
    const lambda_d: f32 = 0.5876;
    const lambda_C: f32 = 0.6563;
    const lambda_F: f32 = 0.4861;

    const fac: f32 = 1.0 / (1.0 / (lambda_F * lambda_F) - 1.0 / (lambda_C * lambda_C));
    const inv_lambda_d_sq: f32 = 1.0 / (lambda_d * lambda_d);

    /* OpenPBR Surface specification v1.1, Eq. (56). */
    let B = (ior - 1.0) * inv_abbe * fac;
    let A = ior - B * inv_lambda_d_sq;

    let wavelength = sample_wavelength(sd.rand_wavelength, None);

    /* OpenPBR Surface specification v1.1, Eq. (55). */
    ior = A + B / sqr(wavelength);
    if backfacing { 1.0 / ior } else { ior }
}

/// Computes Fresnel reflectance of the Generalized Schlick Model.
#[inline(always)]
fn fresnel_generalized_schlick(
    fresnel: &FresnelGeneralizedSchlick,
    ior: f32,
    cos_theta_i: f32,
    r_cos_theta_t: Option<&mut f32>,
) -> Spectrum {
    if fresnel.exponent < 0.0 {
        /* Special case: Use real Fresnel curve to determine the interpolation between F0 and
         * F90. Used by Principled BSDF. */
        let F_real = fresnel_dielectric(cos_theta_i, ior, r_cos_theta_t);
        let F0_real = F0_from_ior(ior);
        let s = saturatef(inverse_lerp(F0_real, 1.0, F_real));
        return mix(fresnel.f0, fresnel.f90, s);
    }

    /* Regular case: Generalized Schlick term. */
    let cos_theta_t_sq = 1.0 - (1.0 - sqr(cos_theta_i)) / sqr(ior);
    if cos_theta_t_sq <= 0.0 {
        /* Total internal reflection */
        return one_spectrum();
    }
    let cos_theta_t = sqrtf(cos_theta_t_sq);
    if let Some(r_cos_theta_t) = r_cos_theta_t {
        *r_cos_theta_t = cos_theta_t;
    }

    /* TODO(lukas): Is a special case for exponent==5 worth it? */
    /* When going from a higher to a lower IOR, we must use the transmitted angle. */
    let fresnel_angle = if ior < 1.0 { cos_theta_t } else { cos_theta_i };
    let s = powf(1.0 - fresnel_angle, fresnel.exponent);
    mix(fresnel.f0, fresnel.f90, s)
}

/* Fresnel of dielectric/conductor/f82 with thin film on top. */

#[inline(always)]
fn fresnel_dielectric_thinfilm(
    kg: &KernelGlobals,
    thin_film: &FresnelThinFilm,
    ior: f32,
    cos_theta_i: f32,
    mut r_cos_theta_t: Option<&mut f32>,
) -> Spectrum {
    let mut F = zero_spectrum();
    for i in 0..SPECTRUM_CHANNELS {
        F[i] = fresnel_iridescence_channel::<false>(
            kg,
            i as i32,
            1.0,
            thin_film.thickness,
            thin_film.ior,
            ior,
            0.0,
            -1.0,
            cos_theta_i,
            r_cos_theta_t.as_deref_mut(),
        );
    }
    F
}

#[inline(always)]
fn fresnel_conductor_thinfilm(
    kg: &KernelGlobals,
    thin_film: &FresnelThinFilm,
    ior: &ComplexSpectrum,
    cos_theta_i: f32,
) -> Spectrum {
    let mut F = zero_spectrum();
    for i in 0..SPECTRUM_CHANNELS {
        let n = ior.re[i];
        let k = ior.im[i];
        F[i] = fresnel_iridescence_channel::<true>(
            kg,
            i as i32,
            1.0,
            thin_film.thickness,
            thin_film.ior,
            n,
            k,
            -1.0,
            cos_theta_i,
            None,
        );
    }
    F
}

#[inline(always)]
fn fresnel_f82_thinfilm(kg: &KernelGlobals, fresnel: &FresnelF82Tint, cos_theta_i: f32) -> Spectrum {
    /* Estimate n and k by reinterpreting F0 and F82 as r and g from "Artist Friendly Metallic
     * Fresnel" by Ole Gulbrandsen. */
    let mut F = zero_spectrum();
    for i in 0..SPECTRUM_CHANNELS {
        let f0 = fresnel.f0[i];
        let r = min(f0, 0.999);
        let g = fresnel_f82_float(1.0 / 7.0, f0, fresnel.b[i]);

        let sqrt_r = sqrtf(r);
        let n = mix((1.0 + sqrt_r) / (1.0 - sqrt_r), (1.0 - r) / (1.0 + r), g);
        let k = safe_sqrtf((r * sqr(n + 1.0) - sqr(n - 1.0)) / (1.0 - r));

        F[i] = fresnel_iridescence_channel::<true>(
            kg,
            i as i32,
            1.0,
            fresnel.thin_film.thickness,
            fresnel.thin_film.ior,
            n,
            k,
            g,
            cos_theta_i,
            None,
        );
    }
    F
}

/// `microfacet_fresnel(kg, fresnel_type, fresnel, ior, ..)`: computes the Fresnel reflectance and transmittance given
/// the Microfacet BSDF and the cosine of the incoming angle `cos_theta_i`.
/// Also returns the cosine of the angle between the normal and the refracted ray as `r_cos_theta_t`
/// if provided. It is written only by models that can transmit, and stays as it is where all light is reflected.
///
/// The original also sets the weight of a thin film that is not valid to 0 in the closure itself. Nobody else reads it, so
/// here this happens in a copy.
#[inline(always)]
pub fn microfacet_fresnel(
    kg: &KernelGlobals,
    fresnel: &Fresnel,
    ior: f32,
    cos_theta_i: f32,
    mut r_cos_theta_t: Option<&mut f32>,
    has_reflection: bool,
    has_transmission: bool,
) -> FresnelCoeff {
    let mut coeff = FresnelCoeff::new(has_reflection, has_transmission);
    let Some(thin_film) = fresnel.thin_film() else {
        if matches!(fresnel, Fresnel::Dielectric) {
            return coeff * fresnel_dielectric(cos_theta_i, ior, r_cos_theta_t);
        }
        /* Purely reflective or refractive closure without Fresnel. Only exclude total internal
         * reflection. */
        if has_transmission && fresnel_dielectric(cos_theta_i, ior, r_cos_theta_t) == 1.0 {
            coeff.transmittance = zero_spectrum();
        }
        return coeff;
    };

    /* Fresnel types that support thin film. */
    let thin_film_valid = thin_film.valid();
    let thin_film_weight = if thin_film_valid { thin_film.weight } else { 0.0 };
    let need_base_fresnel = thin_film_weight < 1.0;

    let mut F_thinfilmed = zero_spectrum();
    let mut F = zero_spectrum();

    match fresnel {
        Fresnel::Conductor(fresnel) => {
            debug_assert!(has_reflection && !has_transmission);

            if thin_film_valid {
                F_thinfilmed = fresnel_conductor_thinfilm(kg, thin_film, &fresnel.ior, cos_theta_i);
            }
            if need_base_fresnel {
                F = fresnel_conductor(cos_theta_i, fresnel.ior);
            }
        }
        Fresnel::F82Tint(fresnel) => {
            debug_assert!(has_reflection && !has_transmission);

            if thin_film_valid {
                F_thinfilmed = fresnel_f82_thinfilm(kg, fresnel, cos_theta_i);
            }
            if need_base_fresnel {
                F = fresnel_f82(cos_theta_i, fresnel.f0, fresnel.b);
            }
        }
        Fresnel::GeneralizedSchlick(fresnel) => {
            if thin_film_valid {
                /* Iridescence doesn't combine well with the general case. We only expose it through the
                 * Principled BSDF for now, so it's fine to not support custom exponents and F90. */
                debug_assert!(fresnel.exponent < 0.0);
                debug_assert!(fresnel.f90 == one_spectrum());

                F_thinfilmed =
                    fresnel_dielectric_thinfilm(kg, thin_film, ior, cos_theta_i, r_cos_theta_t.as_deref_mut());

                /* Apply F0 scaling (here per-channel, since iridescence produces colored output).
                 * Note that the usual approach (as used below) cannot be used here, since F may be below
                 * F0_real. Therefore, use a different approach: Scale the result by (F0 / F0_real), with
                 * the strength of the scaling depending on how close F is to F0_real. There isn't one
                 * single "correct" way to do this, it's just for artistic control anyways. */
                let F0_real = F0_from_ior(ior);
                if F0_real > 1e-5 && !isequal(F_thinfilmed, one_spectrum()) {
                    for i in 0..SPECTRUM_CHANNELS {
                        let s = saturatef(inverse_lerp(1.0, F0_real, F_thinfilmed[i]));
                        let factor = fresnel.f0[i] / F0_real;
                        F_thinfilmed[i] *= mix(1.0, factor, s);
                    }
                }
            }
            if need_base_fresnel {
                F = fresnel_generalized_schlick(fresnel, ior, cos_theta_i, r_cos_theta_t);
            }

            coeff *= fresnel.tint;
        }
        Fresnel::DielectricTint(fresnel) => {
            if thin_film_valid {
                F_thinfilmed =
                    fresnel_dielectric_thinfilm(kg, thin_film, ior, cos_theta_i, r_cos_theta_t.as_deref_mut());
            }
            if need_base_fresnel {
                F = make_spectrum(fresnel_dielectric(cos_theta_i, ior, r_cos_theta_t));
            }
            coeff *= fresnel.tint;
        }
        Fresnel::None | Fresnel::Dielectric => {}
    }

    coeff * endvalue_preserving_mix(F, F_thinfilmed, thin_film_weight)
}

/// `microfacet_fresnel(kg, bsdf, ..)`
#[inline(always)]
pub fn microfacet_fresnel_bsdf(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    cos_theta_i: f32,
    r_cos_theta_t: Option<&mut f32>,
) -> FresnelCoeff {
    /* Whether the closure has reflective or transmissive lobes. */
    let has_reflection = !CLOSURE_IS_REFRACTION(sc.type_);
    let has_transmission = CLOSURE_IS_GLASS(sc.type_) || !has_reflection;

    let bsdf: MicrofacetBsdf = sc.get();
    microfacet_fresnel(
        kg,
        &Fresnel::from_bsdf(sd, &bsdf),
        bsdf.ior,
        cos_theta_i,
        r_cos_theta_t,
        has_reflection,
        has_transmission,
    )
}

#[inline(always)]
fn microfacet_ggx_preserve_energy(kg: &KernelGlobals, sc: &mut ShaderClosure, wi: Float3, Fss: Spectrum) {
    let mut bsdf: MicrofacetBsdf = sc.get();
    let mu = dot(wi, sc.N);
    let y = mu_to_y_index(mu);
    let rough = alpha_to_roughness_index(bsdf.alpha_x, bsdf.alpha_y);

    let E;
    let E_avg;
    if sc.type_ == CLOSURE_BSDF_MICROFACET_GGX_ID || sc.type_ == CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID {
        E = lookup_table_read_2D(kg, rough, y, kg.data.tables.ggx_E, GGX_E_RES_ROUGH, GGX_E_RES_MU);
        E_avg = lookup_table_read(kg, rough, kg.data.tables.ggx_Eavg, GGX_E_RES_ROUGH);
    } else if sc.type_ == CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID {
        let mut ofs = kg.data.tables.ggx_glass_E;
        let mut avg_ofs = kg.data.tables.ggx_glass_Eavg;
        let mut ior = bsdf.ior;
        if ior < 1.0 {
            ior = 1.0 / ior;
            ofs = kg.data.tables.ggx_glass_inv_E;
            avg_ofs = kg.data.tables.ggx_glass_inv_Eavg;
        }
        let z = ior_to_z_index(ior);
        E = lookup_table_read_3D(
            kg,
            rough,
            y,
            z,
            ofs,
            GGX_GLASS_E_RES_ROUGH,
            GGX_GLASS_E_RES_MU,
            GGX_GLASS_E_RES_IOR,
        );
        E_avg = lookup_table_read_2D(kg, rough, z, avg_ofs, GGX_GLASS_E_RES_ROUGH, GGX_GLASS_E_RES_IOR);
    } else {
        /* TODO(OpenPBR): use add LUT for CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID`. */
        debug_assert!(false);
        E = 1.0;
        E_avg = 1.0;
    }

    let missing_factor = (1.0 - E) / E;
    bsdf.energy_scale = 1.0 + missing_factor;
    sc.set(&bsdf);

    /* Check if we need to account for extra darkening/saturation due to multi-bounce Fresnel. */
    if !isequal(Fss, one_spectrum()) {
        /* Fms here is based on the appendix of "Revisiting Physically Based Shading at Imageworks"
         * by Christopher Kulla and Alejandro Conty,
         * with one Fss cancelled out since this is just a multiplier on top of
         * the single-scattering BSDF, which already contains one bounce of Fresnel. */
        let Fms = Fss * E_avg / (one_spectrum() - Fss * (1.0 - E_avg));
        /* Since we already include the energy compensation in bsdf->energy_scale,
         * this term is what's needed to make the full BSDF * weight * energy_scale
         * computation work out to the correct value. */
        let darkening = (one_spectrum() + Fms * missing_factor) / bsdf.energy_scale;
        sc.weight *= darkening;
        sc.sample_weight *= average(darkening);
    }
}

/// This function estimates the albedo of the BSDF (NOT including the bsdf->weight) as caused by
/// the applied Fresnel model for the given view direction.
/// The base microfacet model is assumed to have an albedo of 1 (we have the energy preservation
/// code for that), but e.g. a reflection-only closure with Fresnel applied can end up having
/// a very low overall albedo.
/// This is used to adjust the sample weight, as well as for the Diff/Gloss/Trans Color pass
/// and the Denoising Albedo pass.
///
/// TODO: The Schlick LUT seems to assume energy preservation, which is not true for GGX. if
/// energy-preserving then transmission should just be `1 - reflection`. For dielectric we could
/// probably split the LUT for multiGGX if smooth assumption is not good enough.
pub fn bsdf_microfacet_estimate_albedo(
    kg: &KernelGlobals,
    sd: &ShaderData,
    wi: Float3,
    sc: &ShaderClosure,
    eval_reflection: bool,
    eval_transmission: bool,
) -> Spectrum {
    let bsdf: MicrofacetBsdf = sc.get();
    let cos_NI = dot(wi, sc.N);
    let mut coeff = FresnelCoeff::new(eval_reflection, eval_transmission);

    let fresnel = Fresnel::from_bsdf(sd, &bsdf);
    if fresnel.thin_film().is_some_and(|thin_film| thin_film.valid()) {
        /* Precomputing LUTs for thin-film iridescence isn't viable, so fall back to the specular
         * reflection approximation from the microfacet_fresnel call above in that case. */
    } else if let Fresnel::GeneralizedSchlick(fresnel) = &fresnel {
        /* Use lookup tables for generalized Schlick reflection, otherwise assume smooth surface.
         * Note that even if the reflectance or transmittance would evaluate to zero for
         * #microfacet_fresnel, we still compute it because this contributes to albedo passes. */
        let rough = alpha_to_roughness_index(bsdf.alpha_x, bsdf.alpha_y);
        let s = if fresnel.exponent < 0.0 {
            let z = ior_to_z_index(bsdf.ior);
            let y = mu_to_y_index(cos_NI);
            lookup_table_read_3D(
                kg,
                rough,
                y,
                z,
                kg.data.tables.ggx_gen_schlick_ior_s,
                GGX_GEN_SCHLICK_IOR_S_RES_ROUGH,
                GGX_GEN_SCHLICK_IOR_S_RES_MU,
                GGX_GEN_SCHLICK_IOR_S_RES_IOR,
            )
        } else {
            let z = 1.0 / (0.2 * fresnel.exponent + 1.0);
            let y = mu_to_y_index(cos_NI);
            lookup_table_read_3D(
                kg,
                rough,
                y,
                z,
                kg.data.tables.ggx_gen_schlick_s,
                GGX_GEN_SCHLICK_S_RES_ROUGH,
                GGX_GEN_SCHLICK_S_RES_MU,
                GGX_GEN_SCHLICK_S_RES_IOR,
            )
        };
        coeff *= fresnel.tint * mix(fresnel.f0, fresnel.f90, s);
        return coeff.sum();
    } else if let Fresnel::F82Tint(fresnel) = &fresnel {
        let rough = alpha_to_roughness_index(bsdf.alpha_x, bsdf.alpha_y);
        let y = mu_to_y_index(cos_NI);
        let s = lookup_table_read_3D(
            kg,
            rough,
            y,
            0.5,
            kg.data.tables.ggx_gen_schlick_s,
            GGX_GEN_SCHLICK_S_RES_ROUGH,
            GGX_GEN_SCHLICK_S_RES_MU,
            GGX_GEN_SCHLICK_S_RES_IOR,
        );
        /* TODO: Precompute B factor term and account for it here. */
        return mix(fresnel.f0, one_spectrum(), s) * (eval_reflection as i32 as f32);
    } else if matches!(fresnel, Fresnel::Dielectric | Fresnel::DielectricTint(_)) && bsdf.ior > 1.0 {
        /* We can re-use the ggx_gen_schlick_ior_s table here, since it's already precomputed for our
         * exponent<0 corner case where we use the real dielectric Fresnel. */
        let rough = alpha_to_roughness_index(bsdf.alpha_x, bsdf.alpha_y);
        let z = ior_to_z_index(bsdf.ior);
        let y = mu_to_y_index(cos_NI);
        let s = lookup_table_read_3D(
            kg,
            rough,
            y,
            z,
            kg.data.tables.ggx_gen_schlick_ior_s,
            GGX_GEN_SCHLICK_IOR_S_RES_ROUGH,
            GGX_GEN_SCHLICK_IOR_S_RES_MU,
            GGX_GEN_SCHLICK_IOR_S_RES_IOR,
        );

        coeff *= mix(F0_from_ior(bsdf.ior), 1.0, s);

        /* Tinted dielectric. */
        if let Fresnel::DielectricTint(fresnel) = &fresnel {
            coeff *= fresnel.tint;
            return coeff.sum();
        }

        /* Untinted dielectric. */
        if CLOSURE_IS_GLASS(sc.type_) {
            return coeff.sum();
        }
        return coeff.reflectance;
    } else if sc.type_ == CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID {
        return if eval_transmission { one_spectrum() } else { zero_spectrum() };
    }

    /* Simpler case without the lookup tables. */
    coeff *= microfacet_fresnel_bsdf(kg, sd, sc, cos_NI, None);

    coeff.sum()
}

/// Smith shadowing-masking term, here in the non-separable form.
/// For details, see:
/// Understanding the Masking-Shadowing Function in Microfacet-Based BRDFs.
/// Eric Heitz, JCGT Vol. 3, No. 2, 2014.
/// <https://jcgt.org/published/0003/02/03/>
#[inline(always)]
fn bsdf_lambda_from_sqr_alpha_tan_n<const M_TYPE: i32>(sqr_alpha_tan_n: f32) -> f32 {
    if M_TYPE == MicrofacetType::GGX {
        /* Equation 72. */
        return 0.5 * (sqrtf(1.0 + sqr_alpha_tan_n) - 1.0);
    }
    debug_assert!(M_TYPE == MicrofacetType::BECKMANN);
    /* Approximation from below Equation 69. */
    if sqr_alpha_tan_n < 0.39 {
        /* Equivalent to a >= 1.6f, but also handles sqr_alpha_tan_n == 0.0f cleanly. */
        return 0.0;
    }

    let a = inversesqrtf(sqr_alpha_tan_n);
    ((0.396 * a - 1.259) * a + 1.0) / ((2.181 * a + 3.535) * a)
}

#[inline(always)]
pub fn bsdf_lambda<const M_TYPE: i32>(alpha2: f32, cos_N: f32) -> f32 {
    bsdf_lambda_from_sqr_alpha_tan_n::<M_TYPE>(alpha2 * fmaxf(1.0 / sqr(cos_N) - 1.0, 0.0))
}

#[inline(always)]
pub fn bsdf_aniso_lambda<const M_TYPE: i32>(alpha_x: f32, alpha_y: f32, V: Float3) -> f32 {
    let sqr_alpha_tan_n = (sqr(alpha_x * V.x) + sqr(alpha_y * V.y)) / sqr(V.z);
    bsdf_lambda_from_sqr_alpha_tan_n::<M_TYPE>(sqr_alpha_tan_n)
}

/// `bsdf_G<m_type>(alpha2, cos_N)`: mono-directional shadowing-masking term.
#[inline(always)]
pub fn bsdf_G1<const M_TYPE: i32>(alpha2: f32, cos_N: f32) -> f32 {
    1.0 / (1.0 + bsdf_lambda::<M_TYPE>(alpha2, cos_N))
}

/// `bsdf_G<m_type>(alpha2, cos_NI, cos_NO)`: combined shadowing-masking term.
#[inline(always)]
pub fn bsdf_G<const M_TYPE: i32>(alpha2: f32, cos_NI: f32, cos_NO: f32) -> f32 {
    1.0 / (1.0 + bsdf_lambda::<M_TYPE>(alpha2, cos_NI) + bsdf_lambda::<M_TYPE>(alpha2, cos_NO))
}

/// Normal distribution function.
#[inline(always)]
pub fn bsdf_D<const M_TYPE: i32>(alpha2: f32, cos_NH: f32) -> f32 {
    let cos_NH2 = min(sqr(cos_NH), 1.0);
    let one_minus_cos_NH2 = 1.0 - cos_NH2;

    if M_TYPE == MicrofacetType::BECKMANN {
        return 1.0 / (expf(one_minus_cos_NH2 / (cos_NH2 * alpha2)) * M_PI_F * alpha2 * sqr(cos_NH2));
    }
    debug_assert!(M_TYPE == MicrofacetType::GGX);
    alpha2 / (M_PI_F * sqr(one_minus_cos_NH2 + alpha2 * cos_NH2))
}

#[inline(always)]
pub fn bsdf_aniso_D<const M_TYPE: i32>(alpha_x: f32, alpha_y: f32, mut H: Float3) -> f32 {
    H /= make_float3(alpha_x, alpha_y, 1.0);

    let cos_NH2 = sqr(H.z);
    let alpha2 = alpha_x * alpha_y;

    if M_TYPE == MicrofacetType::BECKMANN {
        return expf(-(sqr(H.x) + sqr(H.y)) / cos_NH2) / (M_PI_F * alpha2 * sqr(cos_NH2));
    }
    debug_assert!(M_TYPE == MicrofacetType::GGX);
    M_1_PI_F / (alpha2 * sqr(len_squared(H)))
}

/// Below certain roughness threshold we can treat closures as perfectly specular.
#[inline(always)]
pub fn alpha_is_almost_specular(alpha_x: f32, alpha_y: f32) -> bool {
    (alpha_x * alpha_y) <= 2e-10
}

/// A specular BSDF has no eval.
#[inline(always)]
pub fn bsdf_microfacet_eval_flag(bsdf: &MicrofacetBsdf) -> i32 {
    if alpha_is_almost_specular(bsdf.alpha_x, bsdf.alpha_y) { 0 } else { SR_BSDF_HAS_EVAL }
}

fn bsdf_microfacet_eval<const M_TYPE: i32>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    wi: Float3,
    wo: Float3,
    pdf: &mut f32,
) -> Spectrum {
    let bsdf: MicrofacetBsdf = sc.get();

    /* Whether the closure has reflective or transmissive lobes. */
    let has_reflection = !CLOSURE_IS_REFRACTION(sc.type_);
    let has_transmission = CLOSURE_IS_GLASS(sc.type_) || !has_reflection;

    let N = sc.N;
    let cos_NI = dot(N, wi);
    let cos_NO = dot(N, wo);

    let alpha_x = bsdf.alpha_x;
    let alpha_y = bsdf.alpha_y;

    let is_transmission = cos_NO < 0.0;

    /* Check whether the pair of directions is valid for evaluation:
     * - Incoming direction has to be in the upper hemisphere (Cycles convention)
     * - Specular cases can't be evaluated, only sampled.
     * - Purely reflective closures can't have refraction.
     * - Purely refractive closures can't have reflection.
     */
    if (cos_NI <= 0.0)
        || bsdf_microfacet_eval_flag(&bsdf) == 0
        || (is_transmission && !has_transmission)
        || (!is_transmission && !has_reflection)
    {
        return zero_spectrum();
    }

    /* Compute half vector. */
    /* TODO: deal with the case when `bsdf->ior` is close to one. */
    /* TODO: check if the refraction configuration is valid. See `btdf_ggx()` in
     * `eevee_bxdf_lib.glsl`. */
    let mut H = if is_transmission { -(bsdf.ior * wo + wi) } else { wi + wo };
    let inv_len_H = safe_divide(1.0, len(H));
    H *= inv_len_H;

    /* Compute Fresnel coefficients. */
    let cos_HI = dot(H, wi);
    let coeff = microfacet_fresnel_bsdf(kg, sd, sc, cos_HI, None);

    if iszero(&coeff) {
        return zero_spectrum();
    }

    let cos_NH = dot(N, H);
    let D;
    let lambdaI;
    let lambdaO;

    if alpha_x == alpha_y {
        /* Isotropic. */
        let alpha2 = alpha_x * alpha_y;
        D = bsdf_D::<M_TYPE>(alpha2, cos_NH);
        lambdaI = bsdf_lambda::<M_TYPE>(alpha2, cos_NI);
        lambdaO = bsdf_lambda::<M_TYPE>(alpha2, cos_NO);
    } else {
        /* Anisotropic. */
        let mut X = zero_float3();
        let mut Y = zero_float3();
        make_orthonormals_tangent(N, bsdf.T, &mut X, &mut Y);

        let local_H = make_float3(dot(X, H), dot(Y, H), cos_NH);
        let local_I = make_float3(dot(X, wi), dot(Y, wi), cos_NI);
        let local_O = make_float3(dot(X, wo), dot(Y, wo), cos_NO);

        D = bsdf_aniso_D::<M_TYPE>(alpha_x, alpha_y, local_H);

        lambdaI = bsdf_aniso_lambda::<M_TYPE>(alpha_x, alpha_y, local_I);
        lambdaO = bsdf_aniso_lambda::<M_TYPE>(alpha_x, alpha_y, local_O);
    }

    let common = D / cos_NI
        * (if is_transmission { sqr(bsdf.ior * inv_len_H) * fabsf(cos_HI * dot(H, wo)) } else { 0.25 });

    let pdf_reflect = average(coeff.reflectance) / average(coeff.sum());
    let lobe_pdf = if is_transmission { 1.0 - pdf_reflect } else { pdf_reflect };

    *pdf = common * lobe_pdf / (1.0 + lambdaI);
    (if is_transmission { coeff.transmittance } else { coeff.reflectance }) * common / (1.0 + lambdaO + lambdaI)
}

fn bsdf_microfacet_sample<const M_TYPE: i32>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float3,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
) -> i32 {
    let bsdf: MicrofacetBsdf = sc.get();

    let N = sc.N;
    let cos_NI = dot(N, wi);
    if cos_NI <= 0.0 {
        /* Incident angle from the lower hemisphere is invalid. */
        return LABEL_NONE;
    }

    let m_eta = bsdf.ior;
    let m_inv_eta = safe_divide(1.0, bsdf.ior);
    let alpha_x = bsdf.alpha_x;
    let alpha_y = bsdf.alpha_y;
    let mut m_singular = alpha_is_almost_specular(alpha_x, alpha_y);

    /* Half vector. */
    let H;
    /* Needed for anisotropic microfacets later. */
    let mut local_H = zero_float3();
    let mut local_I = zero_float3();
    let mut X = zero_float3();
    let mut Y = zero_float3();
    if m_singular {
        H = N;
    } else {
        if alpha_x == alpha_y {
            make_orthonormals(N, &mut X, &mut Y);
        } else {
            make_orthonormals_tangent(N, bsdf.T, &mut X, &mut Y);
        }

        /* Importance sampling with distribution of visible normals. Vectors are transformed to local
         * space before and after sampling. */
        local_I = make_float3(dot(X, wi), dot(Y, wi), cos_NI);
        if M_TYPE == MicrofacetType::GGX {
            local_H = microfacet_ggx_sample_vndf(local_I, alpha_x, alpha_y, Float2::from(rand));
        } else {
            /* m_type == MicrofacetType::BECKMANN */
            local_H = microfacet_beckmann_sample_vndf(local_I, alpha_x, alpha_y, Float2::from(rand));
        }

        H = to_global(local_H, X, Y, N);
    }
    let cos_HI = dot(H, wi);

    /* The angle between the half vector and the refracted ray. Not used when sampling reflection. */
    /* The original leaves it without a value where nothing is transmitted. With rand.z = 1 such a sample goes on as a
     * refraction all the same, with a density of 0: it is thrown away. */
    let mut cos_HO = 0.0;
    /* Compute Fresnel coefficients. */
    let coeff = microfacet_fresnel_bsdf(kg, sd, sc, cos_HI, Some(&mut cos_HO));

    if iszero(&coeff) {
        return LABEL_NONE;
    }

    /* Decide between refraction and reflection based on the energy. */
    let pdf_reflect = average(coeff.reflectance) / average(coeff.sum());
    let do_refract = rand.z >= pdf_reflect;

    /* Compute actual reflected or refracted direction. */
    *wo = if do_refract { refract_angle(wi, H, cos_HO, m_inv_eta) } else { 2.0 * cos_HI * H - wi };

    /* Ensure that the sampled direction lies in the correct hemisphere.
     * Note that the check against Ng is only performed in the sampling code, not the evaluation.
     * This is technically inconsistent, but required in order to avoid shadow terminator artifacts
     * on smooth geometry (which we'd get if we checked Ng in evaluation) while ensuring that
     * sampling doesn't return supposed reflection rays going into the geometry and vice versa.
     * The same is done for other closures as well. */
    let cos_NO = dot(N, *wo);
    let cos_NgO = dot(Ng, *wo);
    if (cos_NgO < 0.0) != do_refract || (cos_NO < 0.0) != do_refract {
        return LABEL_NONE;
    }

    if do_refract {
        *eval = coeff.transmittance;
        *pdf = 1.0 - pdf_reflect;
        /* If the IOR is close enough to 1.0, just treat the interaction as specular. */
        m_singular = m_singular || (fabsf(m_eta - 1.0) < 1e-4);
    } else {
        *eval = coeff.reflectance;
        *pdf = pdf_reflect;
    }

    if m_singular {
        /* Some high number for MIS. */
        *pdf *= 1e6;
        *eval *= 1e6;
    } else {
        let D;
        let lambdaI;
        let lambdaO;

        if alpha_x == alpha_y {
            /* Isotropic. */
            let alpha2 = alpha_x * alpha_y;
            let cos_NH = local_H.z;
            let cos_NO = dot(N, *wo);

            D = bsdf_D::<M_TYPE>(alpha2, cos_NH);
            lambdaO = bsdf_lambda::<M_TYPE>(alpha2, cos_NO);
            lambdaI = bsdf_lambda::<M_TYPE>(alpha2, cos_NI);
        } else {
            /* Anisotropic. */
            let local_O = make_float3(dot(X, *wo), dot(Y, *wo), cos_NO);

            D = bsdf_aniso_D::<M_TYPE>(alpha_x, alpha_y, local_H);

            lambdaO = bsdf_aniso_lambda::<M_TYPE>(alpha_x, alpha_y, local_O);
            lambdaI = bsdf_aniso_lambda::<M_TYPE>(alpha_x, alpha_y, local_I);
        }

        let common = D / cos_NI
            * (if do_refract { fabsf(cos_HI * cos_HO) / sqr(cos_HO + cos_HI * m_inv_eta) } else { 0.25 });

        *pdf *= common / (1.0 + lambdaI);
        *eval *= common / (1.0 + lambdaI + lambdaO);
    }

    *sampled_roughness = make_float2(alpha_x, alpha_y);
    *eta = if do_refract { m_eta } else { 1.0 };

    (if do_refract { LABEL_TRANSMIT } else { LABEL_REFLECT })
        | (if m_singular { LABEL_SINGULAR } else { LABEL_GLOSSY })
}

/* Fresnel term setup functions. These get called after the distribution-specific setup functions
 * like bsdf_microfacet_ggx_setup.
 *
 * They take the Fresnel data by value, store it in slot `fresnel` (from `closure_alloc_extra`) and set the closure
 * `sd.closure[bsdf]` up with it. In the original the caller has written it through the pointer before. */

/// `bsdf->fresnel_type = ..; bsdf->fresnel = ..; bsdf->sample_weight *= average(bsdf_microfacet_estimate_albedo(..))`
#[inline(always)]
fn set_fresnel(kg: &KernelGlobals, sd: &mut ShaderData, bsdf: usize, wi: Float3, fresnel_type: i32, fresnel: i32) {
    let mut data: MicrofacetBsdf = sd.closure[bsdf].get();
    data.fresnel_type = fresnel_type;
    data.fresnel = fresnel;
    sd.closure[bsdf].set(&data);
    let albedo = bsdf_microfacet_estimate_albedo(kg, sd, wi, &sd.closure[bsdf], true, true);
    sd.closure[bsdf].sample_weight *= average(albedo);
}

pub fn bsdf_microfacet_setup_fresnel_conductor(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    bsdf: usize,
    wi: Float3,
    fresnel: i32,
    data: &FresnelConductor,
    preserve_energy: bool,
) {
    sd.set_extra(fresnel, data);
    set_fresnel(kg, sd, bsdf, wi, MicrofacetFresnel::CONDUCTOR, fresnel);

    if preserve_energy {
        microfacet_ggx_preserve_energy(kg, &mut sd.closure[bsdf], wi, fresnel_conductor_Fss(data.ior));
    }
}

pub fn bsdf_microfacet_setup_fresnel_generalized_schlick(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    bsdf: usize,
    wi: Float3,
    fresnel: i32,
    data: &FresnelGeneralizedSchlick,
    preserve_energy: bool,
) {
    let mut data = *data;
    data.f0 = saturate(data.f0);
    sd.set_extra(fresnel, &data);
    set_fresnel(kg, sd, bsdf, wi, MicrofacetFresnel::GENERALIZED_SCHLICK, fresnel);

    if preserve_energy {
        let ior = sd.closure[bsdf].get::<MicrofacetBsdf>().ior;
        /* Multi-bounce Fresnel is only supported for reflective lobes here. */
        let Fss = if is_zero(data.tint.transmittance) {
            let s = if data.exponent < 0.0 {
                let F0 = F0_from_ior(ior);
                let Fss = fresnel_dielectric_Fss(ior);
                saturatef(inverse_lerp(F0, 1.0, Fss))
            } else {
                /* Integral of 2*cosI * (1 - cosI)^exponent over 0...1. */
                2.0 / ((data.exponent + 3.0) * data.exponent + 2.0)
            };
            /* Due to the linearity of the generalized model, this ends up working. */
            data.tint.reflectance * mix(data.f0, data.f90, s)
        } else {
            /* For transmissive BSDFs, assume that the transmissive tint makes up most of the overall
             * color. */
            data.tint.transmittance
        };

        microfacet_ggx_preserve_energy(kg, &mut sd.closure[bsdf], wi, Fss);
    }
}

pub fn bsdf_microfacet_setup_fresnel_f82_tint(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    bsdf: usize,
    wi: Float3,
    fresnel: i32,
    data: &FresnelF82Tint,
    f82_tint: Spectrum,
    preserve_energy: bool,
) {
    let mut data = *data;
    if isequal(f82_tint, one_spectrum()) {
        data.b = zero_spectrum();
    } else {
        data.b = fresnel_f82tint_B(data.f0, f82_tint);
    }

    sd.set_extra(fresnel, &data);
    set_fresnel(kg, sd, bsdf, wi, MicrofacetFresnel::F82_TINT, fresnel);

    if preserve_energy {
        microfacet_ggx_preserve_energy(kg, &mut sd.closure[bsdf], wi, fresnel_f82_Fss(data.f0, data.b));
    }
}

pub fn bsdf_microfacet_setup_fresnel_constant(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    bsdf: usize,
    wi: Float3,
    color: Spectrum,
) {
    /* Constant Fresnel is a special case - the color is already baked into the closure's
     * weight, so we just need to perform the energy preservation. */
    debug_assert!(matches!(
        sd.closure[bsdf].get::<MicrofacetBsdf>().fresnel_type,
        MicrofacetFresnel::NONE | MicrofacetFresnel::DIELECTRIC
    ));

    microfacet_ggx_preserve_energy(kg, &mut sd.closure[bsdf], wi, color);
}

pub fn bsdf_microfacet_setup_fresnel_dielectric(kg: &KernelGlobals, sd: &mut ShaderData, bsdf: usize, wi: Float3) {
    set_fresnel(kg, sd, bsdf, wi, MicrofacetFresnel::DIELECTRIC, FRESNEL_NONE);

    let Fss = fresnel_dielectric_Fss(sd.closure[bsdf].get::<MicrofacetBsdf>().ior);
    microfacet_ggx_preserve_energy(kg, &mut sd.closure[bsdf], wi, make_spectrum(Fss));
}

/* GGX microfacet with Smith shadow-masking from:
 *
 * Microfacet Models for Refraction through Rough Surfaces
 * B. Walter, S. R. Marschner, H. Li, K. E. Torrance, EGSR 2007
 *
 * Anisotropic from:
 *
 * Understanding the Masking-Shadowing Function in Microfacet-Based BRDFs
 * E. Heitz, Research Report 2014
 */

/* The setup functions return ShaderRuntimeFlag bits. `bsdf` is a closure whose `MicrofacetBsdf` is already filled in. */

/// What the six functions below have in common. The Beckmann ones leave `energy_scale` as it is.
#[inline(always)]
fn setup(sc: &mut ShaderClosure, type_: ClosureType, fresnel_type: i32, energy_scale: Option<f32>) -> i32 {
    let mut bsdf: MicrofacetBsdf = sc.get();
    bsdf.alpha_x = saturatef(bsdf.alpha_x);
    bsdf.alpha_y = saturatef(bsdf.alpha_y);

    bsdf.fresnel_type = fresnel_type;
    if let Some(energy_scale) = energy_scale {
        bsdf.energy_scale = energy_scale;
    }
    sc.set(&bsdf);
    sc.type_ = type_;

    bsdf_microfacet_eval_flag(&bsdf)
}

pub fn bsdf_microfacet_ggx_setup(bsdf: &mut ShaderClosure) -> i32 {
    SR_BSDF | setup(bsdf, CLOSURE_BSDF_MICROFACET_GGX_ID, MicrofacetFresnel::NONE, Some(1.0))
}

pub fn bsdf_microfacet_ggx_refraction_setup(bsdf: &mut ShaderClosure) -> i32 {
    SR_BSDF
        | SR_BSDF_HAS_TRANSMISSION
        | setup(bsdf, CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID, MicrofacetFresnel::NONE, Some(1.0))
}

pub fn bsdf_microfacet_ggx_glass_setup(bsdf: &mut ShaderClosure) -> i32 {
    SR_BSDF
        | SR_BSDF_HAS_TRANSMISSION
        | setup(bsdf, CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID, MicrofacetFresnel::DIELECTRIC, Some(1.0))
}

pub fn bsdf_microfacet_blur(sc: &mut ShaderClosure, roughness: f32) {
    let mut bsdf: MicrofacetBsdf = sc.get();

    bsdf.alpha_x = fmaxf(roughness, bsdf.alpha_x);
    bsdf.alpha_y = fmaxf(roughness, bsdf.alpha_y);
    sc.set(&bsdf);
}

pub fn bsdf_microfacet_ggx_eval(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    wi: Float3,
    wo: Float3,
    pdf: &mut f32,
) -> Spectrum {
    sc.get::<MicrofacetBsdf>().energy_scale
        * bsdf_microfacet_eval::<{ MicrofacetType::GGX }>(kg, sd, sc, wi, wo, pdf)
}

pub fn bsdf_microfacet_ggx_sample(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float3,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
) -> i32 {
    let label = bsdf_microfacet_sample::<{ MicrofacetType::GGX }>(
        kg,
        sd,
        sc,
        Ng,
        wi,
        rand,
        eval,
        wo,
        pdf,
        sampled_roughness,
        eta,
    );
    *eval *= sc.get::<MicrofacetBsdf>().energy_scale;
    label
}

/* Beckmann microfacet with Smith shadow-masking from:
 *
 * Microfacet Models for Refraction through Rough Surfaces
 * B. Walter, S. R. Marschner, H. Li, K. E. Torrance, EGSR 2007 */

pub fn bsdf_microfacet_beckmann_setup(bsdf: &mut ShaderClosure) -> i32 {
    SR_BSDF | setup(bsdf, CLOSURE_BSDF_MICROFACET_BECKMANN_ID, MicrofacetFresnel::NONE, None)
}

pub fn bsdf_microfacet_beckmann_refraction_setup(bsdf: &mut ShaderClosure) -> i32 {
    SR_BSDF
        | SR_BSDF_HAS_TRANSMISSION
        | setup(bsdf, CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID, MicrofacetFresnel::NONE, None)
}

pub fn bsdf_microfacet_beckmann_glass_setup(bsdf: &mut ShaderClosure) -> i32 {
    SR_BSDF
        | SR_BSDF_HAS_TRANSMISSION
        | setup(bsdf, CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID, MicrofacetFresnel::DIELECTRIC, None)
}

pub fn bsdf_microfacet_beckmann_eval(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    wi: Float3,
    wo: Float3,
    pdf: &mut f32,
) -> Spectrum {
    bsdf_microfacet_eval::<{ MicrofacetType::BECKMANN }>(kg, sd, sc, wi, wo, pdf)
}

pub fn bsdf_microfacet_beckmann_sample(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float3,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
) -> i32 {
    bsdf_microfacet_sample::<{ MicrofacetType::BECKMANN }>(
        kg,
        sd,
        sc,
        Ng,
        wi,
        rand,
        eval,
        wo,
        pdf,
        sampled_roughness,
        eta,
    )
}

/// The data goes to slot `fresnel`, as in the functions above.
pub fn bsdf_dielectric_tint_setup(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    bsdf: usize,
    fresnel: i32,
    data: &FresnelDielectricTint,
    reflective_caustics: bool,
    refractive_caustics: bool,
    is_beckmann: bool,
    preserve_energy: bool,
) {
    let mut data = *data;
    data.tint.reflectance *= reflective_caustics as i32 as f32;
    data.tint.transmittance *= refractive_caustics as i32 as f32;
    let has_reflection = !is_zero(data.tint.reflectance);
    let has_transmission = !is_zero(data.tint.transmittance);
    sd.set_extra(fresnel, &data);

    let sc = &mut sd.closure[bsdf];
    sd.runtime_flag |= if has_reflection && has_transmission {
        if is_beckmann { bsdf_microfacet_beckmann_glass_setup(sc) } else { bsdf_microfacet_ggx_glass_setup(sc) }
    } else if has_transmission {
        if is_beckmann {
            bsdf_microfacet_beckmann_refraction_setup(sc)
        } else {
            bsdf_microfacet_ggx_refraction_setup(sc)
        }
    } else if is_beckmann {
        bsdf_microfacet_beckmann_setup(sc)
    } else {
        bsdf_microfacet_ggx_setup(sc)
    };

    let wi = sd.wi;
    set_fresnel(kg, sd, bsdf, wi, MicrofacetFresnel::DIELECTRIC_TINT, fresnel);

    if !preserve_energy {
        return;
    }

    let Fss = if has_transmission {
        /* Assume that the transmissive tint makes up most of the overall color. */
        data.tint.transmittance
    } else {
        /* For purely reflective closures, use the reflection component. */
        fresnel_dielectric_Fss(sd.closure[bsdf].get::<MicrofacetBsdf>().ior) * data.tint.reflectance
    };

    microfacet_ggx_preserve_energy(kg, &mut sd.closure[bsdf], wi, Fss);
}

/* ------------------------------------------------------------------------------------------ */
/* Dielectric in thin-walled mode
 *
 * An infinitesimally thin sheet of dielectric, following OpenPBR spec
 * https://academysoftwarefoundation.github.io/OpenPBR/#model/thin-walledcase
 *
 * It is approximated by a reflected lobe and a transmitted lobe, the respective weights of both
 * lobes are analytically computed by summing up infinite geometric series that account for
 * internal reflections.
 *
 * The reflected lobe is a glossy lobe with given roughness.
 * The transmitted lobe is modeled as a mirrored reflection with modified roughness. */

/// `fresnel_type` is `GENERALIZED_SCHLICK` or `DIELECTRIC_TINT`.
#[inline(always)]
pub fn bsdf_thin_glass_fresnel(
    kg: &KernelGlobals,
    reflective: bool,
    refractive: bool,
    fresnel_type: i32,
    tint: FresnelCoeff,
    mut thinfilm: FresnelThinFilm,
    ior: f32,
    cos_theta_i: f32,
) -> FresnelCoeff {
    debug_assert!(matches!(fresnel_type, MicrofacetFresnel::GENERALIZED_SCHLICK | MicrofacetFresnel::DIELECTRIC_TINT));
    let fresnel = |thinfilm: FresnelThinFilm| {
        if fresnel_type == MicrofacetFresnel::GENERALIZED_SCHLICK {
            Fresnel::GeneralizedSchlick(generalized_schlick_setup(
                ior,
                reflective,
                refractive,
                tint.reflectance,
                one_spectrum(),
                thinfilm,
            ))
        } else {
            Fresnel::DielectricTint(FresnelDielectricTint {
                thin_film: thinfilm,
                tint: FresnelCoeff::new(reflective, refractive),
            })
        }
    };

    /* Fresnel coefficients at the front side. */
    /* The original leaves this without a value where all light is reflected (IOR of 1 or below, or a thin film whose
     * reflection is rounded to 1). Then nothing is transmitted, and with 0 the color below is 0 too. */
    let mut cos_theta_t = 0.0;

    let mut front =
        microfacet_fresnel(kg, &fresnel(thinfilm), ior, cos_theta_i, Some(&mut cos_theta_t), true, true);
    if iszero(&front) {
        return front;
    }

    /* transmission_tint gives the transmittance through the thin glass at normal incidence due to
     * absorption. Compute the transmittance at oblique angle according to Beer-Lambert law. */
    let color = if is_zero(cos_theta_t) { zero_spectrum() } else { power(tint.transmittance, -1.0 / cos_theta_t) };

    /* Fresnel coefficients at the back side. */
    let back = if thinfilm.valid() {
        let inv_ior = 1.0 / ior;
        adjust_thin_film_ior_at_backface(&mut thinfilm.ior, inv_ior);
        microfacet_fresnel(kg, &fresnel(thinfilm), inv_ior, -cos_theta_t, None, true, true)
    } else {
        front
    };

    if fresnel_type == MicrofacetFresnel::DIELECTRIC_TINT {
        front.reflectance *= tint.reflectance;
    }

    /* Account for internal reflections, t' = ct1t2 + ct1(r2c)^2t2 + ct1(r2c)^4t2 + ... */
    let transmittance = safe_divide(
        color * front.transmittance * back.transmittance,
        1.0 - sqr(back.reflectance * color),
    );
    /* r' = r1 + ct1r2ct2 + ct1(r2c)^3t2 + ... */
    let reflectance = front.reflectance + transmittance * back.reflectance * color;

    FresnelCoeff { reflectance, transmittance }
}

#[inline(always)]
fn bsdf_thin_glass_reflection_setup(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    color: Spectrum,
    weight: Spectrum,
    N: Float3,
    alpha: f32,
) {
    if let Some(bsdf) = bsdf_alloc(sd, weight) {
        let sc = &mut sd.closure[bsdf];
        sc.N = N;
        sc.set(&MicrofacetBsdf {
            alpha_x: alpha,
            alpha_y: alpha,
            ior: 1.0,
            energy_scale: 1.0,
            fresnel_type: MicrofacetFresnel::NONE,
            fresnel: FRESNEL_NONE,
            T: zero_float3(),
        });
        sd.runtime_flag |= bsdf_microfacet_ggx_setup(sc);
        let wi = sd.wi;
        bsdf_microfacet_setup_fresnel_constant(kg, sd, bsdf, wi, color);
    }
}

/// Roughen the transmission lobe since it undergoes two refraction events.
/// From "Revisiting Physically Based Shading at Imageworks" by Christopher Kulla and Alejandro
/// Conty, Page 40.
/// NOTE:
/// 1. the number 3.7 in the slides is a typo, it should be 1.7 * 2, which is 3.4.
/// 2. `sqrt()` is removed because the original mapping applies on roughness, but we apply on alpha.
#[inline(always)]
pub fn bsdf_thin_glass_transmission_alpha(alpha: f32, eta: f32) -> f32 {
    saturatef(alpha * 3.4 * (eta - 1.0) * sqr(eta - 0.5) / (sqr(eta) * eta))
}

#[inline(always)]
fn bsdf_thin_glass_transmission_setup(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    weight: Spectrum,
    N: Float3,
    alpha: f32,
    ior: f32,
    ray_visibility: PathRayVisibility,
    path_flag: u32,
) {
    let transmission_alpha = bsdf_thin_glass_transmission_alpha(alpha, ior);
    if (ray_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0
        && alpha_is_almost_specular(transmission_alpha, transmission_alpha)
    {
        /* Smooth thin glass does not bend the ray and is effectively transparent, allocate transparent
         * closures for non-camera rays to improve sampling and keep render passes intact. */
        bsdf_transparent_setup(sd, weight, path_flag);
        return;
    }

    /* Model double refraction events as one reflection event with the incident ray mirrored along
     * the surface. */
    if let Some(bsdf) = bsdf_alloc(sd, weight) {
        let data = MicrofacetBsdf {
            alpha_x: transmission_alpha,
            alpha_y: transmission_alpha,
            ior: 1.0,
            fresnel_type: MicrofacetFresnel::NONE,
            fresnel: FRESNEL_NONE,
            energy_scale: 1.0,
            T: zero_float3(),
        };
        let sc = &mut sd.closure[bsdf];
        sc.N = -N;
        sc.set(&data);
        sc.type_ = CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID;
        sd.runtime_flag |= SR_BSDF | SR_BSDF_HAS_TRANSMISSION | bsdf_microfacet_eval_flag(&data);
        let wi = reflect(sd.wi, N);
        bsdf_microfacet_setup_fresnel_constant(kg, sd, bsdf, wi, one_spectrum());
    }
}

pub fn bsdf_thin_glass_transmission_eval(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    wi: Float3,
    wo: Float3,
    pdf: &mut f32,
) -> Spectrum {
    bsdf_microfacet_ggx_eval(kg, sd, sc, reflect(wi, sc.N), wo, pdf)
}

pub fn bsdf_thin_glass_transmission_sample(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float3,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
) -> i32 {
    let bsdf: MicrofacetBsdf = sc.get();
    if alpha_is_almost_specular(bsdf.alpha_x, bsdf.alpha_y) {
        /* Effectively transparent. */
        *wo = -wi;

        /* Some high number for MIS. */
        /* TODO(weizhen): the magic number 1e6f is used in various places, either change it to a define
         * or extract a function. */
        *pdf = 1e6;
        *eval = one_spectrum() * 1e6;

        *sampled_roughness = zero_float2();
        *eta = 1.0;
        return LABEL_TRANSMIT | LABEL_SINGULAR;
    }

    let label =
        bsdf_microfacet_ggx_sample(kg, sd, sc, -Ng, reflect(wi, sc.N), rand, eval, wo, pdf, sampled_roughness, eta);
    if label == LABEL_NONE {
        return LABEL_NONE;
    }
    LABEL_TRANSMIT | LABEL_GLOSSY
}

/// `fresnel_type` is a `MicrofacetFresnel`. Returns how much is reflected and how much goes through.
pub fn bsdf_thin_glass_setup(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    reflective: bool,
    refractive: bool,
    fresnel_type: i32,
    tint: FresnelCoeff,
    weight: Spectrum,
    N: Float3,
    alpha: f32,
    ior: f32,
    thinfilm: FresnelThinFilm,
    ray_visibility: PathRayVisibility,
    path_flag: u32,
) -> FresnelCoeff {
    let cos_theta_i = dot(N, sd.wi);
    let fresnel = bsdf_thin_glass_fresnel(kg, reflective, refractive, fresnel_type, tint, thinfilm, ior, cos_theta_i);

    bsdf_thin_glass_reflection_setup(kg, sd, tint.reflectance, fresnel.reflectance * weight, N, alpha);
    bsdf_thin_glass_transmission_setup(
        kg,
        sd,
        fresnel.transmittance * weight,
        N,
        alpha,
        ior,
        ray_visibility,
        path_flag,
    );

    fresnel
}

/// Anisotropic mapping, OpenPBR Surface specification v1.1, Eq. (20).
#[inline(always)]
pub fn openpbr_anisotropic_roughness(roughness: f32, anisotropy: f32, tangent: Float3) -> Float2 {
    let mut alpha = make_float2_f(sqr(roughness));

    if anisotropy > 0.0 && !is_zero(tangent) && !alpha_is_almost_specular(alpha.x, alpha.y) {
        alpha.x *= sqrtf(2.0 / (1.0 + sqr(1.0 - anisotropy)));
        alpha.y = (1.0 - anisotropy) * alpha.x;
        /* Clamp so that the closure is not treated as specular. */
        /* TODO(OpenPBR): maybe multiplicative roughness is not a good criteria. */
        alpha = max(alpha, make_float2_f(1.5e-5));
    }

    alpha
}

/// Given the transmittance through a slab at normal incidence, compute the transmittance at a
/// certain incident angle, based on Beer-Lambert law.
#[inline(always)]
fn slab_color_at_angle(color: Float3, cos_theta_i: f32, ior: f32) -> Spectrum {
    let optical_depth = ior * inversesqrtf(sqr(ior) - (1.0 - sqr(cos_theta_i)));
    power(color, optical_depth)
}

/// Set up coat BSDF, and return the coat albedo for layering.
///
/// The original also writes the corrected normal and the tint for the viewing angle back into `coat`; none of its callers
/// uses them afterwards.
pub fn bsdf_coat_setup(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    ray_visibility: PathRayVisibility,
    coat: &Coat,
    weight: Float3,
) -> Spectrum {
    let reflective_caustics =
        kg.data.integrator.caustics_reflective != 0 || (ray_visibility & PATH_RAY_VISIBILITY_DIFFUSE) == 0;

    let coat_N = maybe_ensure_valid_specular_reflection(sd, coat.N);

    let mut coat_tint = coat.tint;
    if !isequal(coat_tint, one_spectrum()) {
        /* Compute the color at viewing angle, based on the given tint at normal incidence.
         * OpenPBR Surface Specification v1.1, Section 3.4.2.
         * NOTE(OpenPBR): Eq. (77) requires the cosines of both the incoming and the outgoing
         * directions, but we only have access to the incoming direction. We therefore assume that the
         * refracted cosine of both directions are the same. The same approximation is done in Adobe's
         * implementation. */
        let cosNI = dot(sd.wi, coat_N);
        coat_tint = slab_color_at_angle(coat_tint, cosNI, coat.ior);
    }

    let mut albedo = zero_spectrum();
    if reflective_caustics && let Some(bsdf) = bsdf_alloc_maybe_emission(sd, coat.weight * weight) {
        let alpha = openpbr_anisotropic_roughness(coat.roughness, coat.anisotropy, coat.T);
        let sc = &mut sd.closure[bsdf];
        sc.N = coat_N;
        sc.set(&MicrofacetBsdf {
            alpha_x: alpha.x,
            alpha_y: alpha.y,
            ior: coat.ior,
            energy_scale: 1.0,
            fresnel_type: MicrofacetFresnel::NONE,
            fresnel: FRESNEL_NONE,
            T: coat.T,
        });

        let runtime_flag = bsdf_microfacet_ggx_setup(sc);
        if bsdf != MAX_CLOSURE {
            /* Add flag only if the closure is actually allocated in `sd->closure`. */
            sd.runtime_flag |= runtime_flag;
        }
        let wi = sd.wi;
        bsdf_microfacet_setup_fresnel_dielectric(kg, sd, bsdf, wi);

        albedo = bsdf_microfacet_estimate_albedo(kg, sd, wi, &sd.closure[bsdf], true, false);
    }

    /* Attenuate lower layers. */
    (1.0 - coat_tint * (1.0 - albedo)) * coat.weight * weight
}
