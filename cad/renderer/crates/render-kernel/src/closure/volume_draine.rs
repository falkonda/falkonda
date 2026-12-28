/* SPDX-FileCopyrightText: 2011-2024 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/volume_draine.h`.

use render_math::*;

use crate::closure::closure_struct;
use crate::closure::volume_util::*;
use crate::svm::types::CLOSURE_VOLUME_DRAINE_ID;
use crate::types::*;

/* DRAINE CLOSURE */

closure_struct! {
    VolumeClosureData;
    pub struct DraineVolume {
        pub g: f32,
        pub alpha: f32,
    }
}

/// `volume` has its data already. Returns the `SR_*` flags to add.
pub fn volume_draine_setup(volume: &mut ShaderClosure) -> i32 {
    volume.type_ = CLOSURE_VOLUME_DRAINE_ID;
    /* clamp anisotropy */
    let mut data = volume.get::<DraineVolume>();
    data.g = signf(data.g) * min(fabsf(data.g), 1.0 - 1e-3);
    volume.set(&data);

    SR_SCATTER
}

pub fn volume_draine_eval(sd: &ShaderData, svc: &ShaderVolumeClosure, wo: Float3, pdf: &mut f32) -> Spectrum {
    let volume = svc.get::<DraineVolume>();

    /* note that wi points towards the viewer */
    let cos_theta = dot(-sd.wi, wo);
    *pdf = phase_draine(cos_theta, volume.g, volume.alpha);

    make_spectrum(*pdf)
}

pub fn volume_draine_sample(
    sd: &ShaderData,
    svc: &ShaderVolumeClosure,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let volume = svc.get::<DraineVolume>();

    /* note that wi points towards the viewer and so is used negated */
    *wo = phase_draine_sample(-sd.wi, volume.g, volume.alpha, rand, pdf);
    *eval = make_spectrum(*pdf); /* perfect importance sampling */

    LABEL_VOLUME_SCATTER
}
