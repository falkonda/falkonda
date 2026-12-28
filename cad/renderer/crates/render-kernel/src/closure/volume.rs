/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/volume.h`.

use render_math::*;

use crate::closure::volume_draine::*;
use crate::closure::volume_fournier_forand::*;
use crate::closure::volume_henyey_greenstein::*;
use crate::closure::volume_rayleigh::*;
use crate::globals::KernelGlobals;
use crate::svm::types::*;
use crate::types::*;

/* VOLUME EXTINCTION */

pub fn volume_extinction_setup(sd: &mut ShaderData, weight: Spectrum) {
    if (sd.runtime_flag & SR_EXTINCTION) != 0 {
        sd.closure_transparent_extinction += weight;
    } else {
        sd.runtime_flag |= SR_EXTINCTION;
        sd.closure_transparent_extinction = weight;
    }
}

/* VOLUME SCATTERING */

pub fn volume_phase_eval(sd: &ShaderData, svc: &ShaderVolumeClosure, wo: Float3, pdf: &mut f32) -> Spectrum {
    match svc.type_ {
        CLOSURE_VOLUME_FOURNIER_FORAND_ID => volume_fournier_forand_eval(sd, svc, wo, pdf),
        CLOSURE_VOLUME_RAYLEIGH_ID => volume_rayleigh_eval(sd, wo, pdf),
        CLOSURE_VOLUME_DRAINE_ID => volume_draine_eval(sd, svc, wo, pdf),
        CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID => volume_henyey_greenstein_eval(sd, svc, wo, pdf),
        _ => {
            debug_assert!(false);
            *pdf = 0.0;
            zero_spectrum()
        }
    }
}

/// Returns a `ClosureLabel`.
pub fn volume_phase_sample(
    sd: &ShaderData,
    svc: &ShaderVolumeClosure,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    match svc.type_ {
        CLOSURE_VOLUME_FOURNIER_FORAND_ID => volume_fournier_forand_sample(sd, svc, rand, eval, wo, pdf),
        CLOSURE_VOLUME_RAYLEIGH_ID => volume_rayleigh_sample(sd, rand, eval, wo, pdf),
        CLOSURE_VOLUME_DRAINE_ID => volume_draine_sample(sd, svc, rand, eval, wo, pdf),
        CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID => volume_henyey_greenstein_sample(sd, svc, rand, eval, wo, pdf),
        _ => {
            debug_assert!(false);
            *pdf = 0.0;
            0
        }
    }
}

/// Widen the compact ray differential dD after a phase function scatter to
/// match the lobe's angular spread. See bsdf_widen_dD for details.
#[inline(always)]
pub fn volume_phase_widen_dD(kg: &KernelGlobals, prev_dD: f32, sampled_roughness: f32) -> f32 {
    max(prev_dD, kg.data.integrator.differential_widen_scale * sampled_roughness)
}

pub fn volume_phase_equal(c1: &ShaderClosure, c2: &ShaderClosure) -> bool {
    if c1.type_ != c2.type_ {
        return false;
    }
    match c1.type_ {
        CLOSURE_VOLUME_FOURNIER_FORAND_ID => {
            let v1 = c1.get::<FournierForandVolume>();
            let v2 = c2.get::<FournierForandVolume>();
            v1.c1 == v2.c1 && v1.c2 == v2.c2 && v1.c3 == v2.c3
        }
        CLOSURE_VOLUME_RAYLEIGH_ID => true,
        CLOSURE_VOLUME_DRAINE_ID => {
            let v1 = c1.get::<DraineVolume>();
            let v2 = c2.get::<DraineVolume>();
            v1.g == v2.g && v1.alpha == v2.alpha
        }
        CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID => {
            let v1 = c1.get::<HenyeyGreensteinVolume>();
            let v2 = c2.get::<HenyeyGreensteinVolume>();
            v1.g == v2.g
        }
        _ => false,
    }
}

/// Approximate phase functions as Henyey-Greenstein for volume guiding.
pub fn volume_phase_get_g(svc: &ShaderVolumeClosure) -> f32 {
    match svc.type_ {
        CLOSURE_VOLUME_FOURNIER_FORAND_ID => 1.0,
        /* Approximate as isotropic */
        CLOSURE_VOLUME_RAYLEIGH_ID => 0.0,
        /* Approximate as HG */
        CLOSURE_VOLUME_DRAINE_ID => svc.get::<DraineVolume>().g,
        CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID => svc.get::<HenyeyGreensteinVolume>().g,
        _ => 0.0,
    }
}

/* Volume sampling utilities. */

/// Ignore paths that have volume throughput below this value, to avoid unnecessary work
/// and precision issues.
pub const VOLUME_THROUGHPUT_EPSILON: f32 = 1e-6;

pub fn volume_color_transmittance(sigma: Spectrum, t: f32) -> Spectrum {
    exp(-sigma * t)
}
pub fn volume_channel_get(value: Spectrum, channel: i32) -> f32 {
    value[channel as usize]
}
/// Sample color channel proportional to throughput and single scattering albedo, to significantly
/// reduce noise with many bounce, following:
///
/// "Practical and Controllable Subsurface Scattering for Production Path Tracing".
/// Matt Jen-Yuan Chiang, Peter Kutz, Brent Burley. SIGGRAPH 2016.
pub fn volume_sample_channel_pdf(albedo: Spectrum, throughput: Spectrum) -> Spectrum {
    let weights = fabs(throughput * albedo);
    let sum_weights = reduce_add(weights);

    if (1.0 - sum_weights) < 1.0 {
        /* The same as `sum_weights > 0.0f`, but avoids the case where `sum_weight` is denormal, which
         * could produce `nan` after division. */
        return weights / sum_weights;
    }

    make_spectrum(1.0 / 3.0)
}
pub fn volume_sample_channel(albedo: Spectrum, throughput: Spectrum, rand: &mut f32, pdf: &mut Spectrum) -> i32 {
    *pdf = volume_sample_channel_pdf(albedo, throughput);

    let mut pdf_sum = 0.0;
    for i in 0..3 {
        let channel_pdf = pdf[i];
        if *rand < pdf_sum + channel_pdf {
            /* Rescale to reuse. */
            *rand = (*rand - pdf_sum) / channel_pdf;
            return i as i32;
        }
        pdf_sum += channel_pdf;
    }
    2
}
