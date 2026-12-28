/* SPDX-FileCopyrightText: Copyright 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_sheen.h`.

//!
//! Shading model by Tizian Zeltner, Brent Burley, Matt Jen-Yuan Chiang:
//! "Practical Multiple-Scattering Sheen Using Linearly Transformed Cosines" (2022)
//! <https://tizianzeltner.com/projects/Zeltner2022Practical/>

use render_math::*;

use crate::closure::alloc::*;
use crate::closure::closure_struct;
use crate::constants::*;
use crate::globals::KernelGlobals;
use crate::sample::mapping::{make_orthonormals_safe_tangent, sample_uniform_disk};
use crate::svm::types::{CLOSURE_BSDF_SHEEN_ID, CLOSURE_NONE_ID};
use crate::types::*;
use crate::util::lookup_table::lookup_table_read_2D;

closure_struct! {
    ClosureData;
    pub struct SheenBsdf {
        pub roughness: f32,
        pub transformA: f32,
        pub transformB: f32,
        pub T: Float3,
        pub B: Float3,
    }
}

/// Set up sheen BSDF, and return the closure albedo for layering.
pub fn bsdf_sheen_setup(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    weight: Spectrum,
    tint: Spectrum,
    N: Float3,
    roughness: f32,
) -> Spectrum {
    let Some(bsdf) = bsdf_alloc_maybe_emission(sd, weight) else {
        return zero_spectrum();
    };

    let wi = sd.wi;
    let sc = &mut sd.closure[bsdf];
    sc.type_ = CLOSURE_BSDF_SHEEN_ID;
    sc.N = N;
    let roughness = clamp(roughness, 1e-3, 1.0);
    let mut T = zero_float3();
    let mut B = zero_float3();
    make_orthonormals_safe_tangent(sc.N, wi, &mut T, &mut B);
    let cosNI = dot(sc.N, wi);

    let offset = kg.data.tables.sheen_ltc;
    let transformA = lookup_table_read_2D(kg, cosNI, roughness, offset, SHEEN_RES_MU, SHEEN_RES_ROUGH);
    let transformB = lookup_table_read_2D(
        kg,
        cosNI,
        roughness,
        offset + SHEEN_RES_MU * SHEEN_RES_ROUGH,
        SHEEN_RES_MU,
        SHEEN_RES_ROUGH,
    );
    let albedo = lookup_table_read_2D(
        kg,
        cosNI,
        roughness,
        offset + 2 * SHEEN_RES_MU * SHEEN_RES_ROUGH,
        SHEEN_RES_MU,
        SHEEN_RES_ROUGH,
    );
    sc.set(&SheenBsdf { roughness, transformA, transformB, T, B });

    /* If the given roughness and angle result in an invalid LTC, skip the closure. */
    if fabsf(transformA) < 1e-5 || albedo < 1e-5 {
        sc.type_ = CLOSURE_NONE_ID;
        sc.sample_weight = 0.0;
        return zero_spectrum();
    }

    sc.weight *= tint * albedo;
    sc.sample_weight = closure_sample_weight(sd.runtime_flag, &mut sc.weight);
    if bsdf != MAX_CLOSURE {
        /* Add flag only if the closure is actually allocated in `sd->closure`. */
        sd.runtime_flag |= SR_BSDF | SR_BSDF_HAS_EVAL;
    }

    /* OpenPBR Surface specification v1.1, Eq. (81). */
    weight * albedo
}

pub fn bsdf_sheen_eval(sc: &ShaderClosure, _wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let bsdf: SheenBsdf = sc.get();
    let N = sc.N;
    let T = bsdf.T;
    let B = bsdf.B;
    let a = bsdf.transformA;
    let b = bsdf.transformB;

    let localO = to_local(wo, T, B, N);

    let lenSqr = sqr(a * localO.x + b * localO.z) + sqr(a * localO.y) + sqr(localO.z);
    let val = M_1_PI_F * fmaxf(localO.z, 0.0) * sqr(a / lenSqr);

    *pdf = val;
    make_spectrum(val)
}

pub fn bsdf_sheen_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    _wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let bsdf: SheenBsdf = sc.get();
    let N = sc.N;
    let T = bsdf.T;
    let B = bsdf.B;
    let a = bsdf.transformA;
    let b = bsdf.transformB;

    let disk = sample_uniform_disk(rand);
    let diskZ = safe_sqrtf(1.0 - dot(disk, disk));
    let localO = normalize(make_float3(disk.x - diskZ * b, disk.y, diskZ * a));

    *wo = to_global(localO, T, B, N);

    if dot(Ng, *wo) <= 0.0 {
        *eval = zero_spectrum();
        *pdf = 0.0;
        return LABEL_REFLECT | LABEL_DIFFUSE;
    }

    let lenSqr = sqr(a * localO.x + b * localO.z) + sqr(a * localO.y) + sqr(localO.z);
    let val = M_1_PI_F * localO.z * sqr(a / lenSqr);
    *pdf = val;
    *eval = make_spectrum(val);

    LABEL_REFLECT | LABEL_DIFFUSE
}
