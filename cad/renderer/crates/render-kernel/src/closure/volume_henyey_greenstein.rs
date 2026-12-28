/* SPDX-FileCopyrightText: 2011-2024 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/volume_henyey_greenstein.h`.

use render_math::*;

use crate::closure::closure_struct;
use crate::closure::volume_util::*;
use crate::svm::types::CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID;
use crate::types::*;

/* HENYEY-GREENSTEIN CLOSURE */

closure_struct! {
    VolumeClosureData;
    pub struct HenyeyGreensteinVolume {
        pub g: f32,
    }
}

/// `volume` has its data already. Returns the `SR_*` flags to add.
pub fn volume_henyey_greenstein_setup(volume: &mut ShaderClosure) -> i32 {
    volume.type_ = CLOSURE_VOLUME_HENYEY_GREENSTEIN_ID;
    /* clamp anisotropy to avoid delta function */
    let mut data = volume.get::<HenyeyGreensteinVolume>();
    data.g = signf(data.g) * min(fabsf(data.g), 1.0 - 1e-3);
    volume.set(&data);

    SR_SCATTER
}

pub fn volume_henyey_greenstein_eval(
    sd: &ShaderData,
    svc: &ShaderVolumeClosure,
    wo: Float3,
    pdf: &mut f32,
) -> Spectrum {
    let volume = svc.get::<HenyeyGreensteinVolume>();

    /* note that wi points towards the viewer */
    let cos_theta = dot(-sd.wi, wo);
    *pdf = phase_henyey_greenstein(cos_theta, volume.g);

    make_spectrum(*pdf)
}

pub fn volume_henyey_greenstein_sample(
    sd: &ShaderData,
    svc: &ShaderVolumeClosure,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let volume = svc.get::<HenyeyGreensteinVolume>();

    /* note that wi points towards the viewer and so is used negated */
    *wo = phase_henyey_greenstein_sample(-sd.wi, volume.g, rand, pdf);
    *eval = make_spectrum(*pdf); /* perfect importance sampling */

    LABEL_VOLUME_SCATTER
}
