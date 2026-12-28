/* SPDX-FileCopyrightText: 2011-2024 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/volume_fournier_forand.h`.

use render_math::*;

use crate::closure::closure_struct;
use crate::closure::volume_util::*;
use crate::svm::types::CLOSURE_VOLUME_FOURNIER_FORAND_ID;
use crate::types::*;

/* FOURNIER-FORAND CLOSURE */

closure_struct! {
    VolumeClosureData;
    /// Precomputed coefficients, based on B and IOR
    pub struct FournierForandVolume {
        pub c1: f32,
        pub c2: f32,
        pub c3: f32,
    }
}

pub fn volume_fournier_forand_setup(volume: &mut ShaderClosure, B: f32, IOR: f32) -> i32 {
    volume.type_ = CLOSURE_VOLUME_FOURNIER_FORAND_ID;

    /* clamp backscatter fraction to avoid delta function */
    let B = min(fabsf(B), 0.5 - 1e-3);
    let IOR = max(IOR, 1.0 + 1e-3);
    let coeffs = phase_fournier_forand_coeffs(B, IOR);
    volume.set(&FournierForandVolume { c1: coeffs.x, c2: coeffs.y, c3: coeffs.z });

    SR_SCATTER
}

pub fn volume_fournier_forand_eval(sd: &ShaderData, svc: &ShaderVolumeClosure, wo: Float3, pdf: &mut f32) -> Spectrum {
    let volume = svc.get::<FournierForandVolume>();
    let coeffs = make_float3(volume.c1, volume.c2, volume.c3);

    /* note that wi points towards the viewer */
    let cos_theta = dot(-sd.wi, wo);
    *pdf = phase_fournier_forand(cos_theta, coeffs);

    make_spectrum(*pdf)
}

pub fn volume_fournier_forand_sample(
    sd: &ShaderData,
    svc: &ShaderVolumeClosure,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let volume = svc.get::<FournierForandVolume>();
    let coeffs = make_float3(volume.c1, volume.c2, volume.c3);

    /* note that wi points towards the viewer and so is used negated */
    *wo = phase_fournier_forand_sample(-sd.wi, coeffs, rand, pdf);
    *eval = make_spectrum(*pdf); /* perfect importance sampling */

    LABEL_VOLUME_SCATTER
}
