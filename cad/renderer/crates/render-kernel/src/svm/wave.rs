/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/wave.h`.

use render_math::*;

use crate::svm::fractal_noise::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Wave */

pub fn svm_wave(
    type_: NodeWaveType,
    bands_dir: NodeWaveBandsDirection,
    rings_dir: NodeWaveRingsDirection,
    profile: NodeWaveProfile,
    mut p: Float3,
    distortion: f32,
    detail: f32,
    dscale: f32,
    droughness: f32,
    phase: f32,
) -> f32 {
    /* Prevent precision issues on unit coordinates. */
    p = (p + 0.000001) * 0.999999;

    let mut n;

    if type_ == NODE_WAVE_BANDS {
        if bands_dir == NODE_WAVE_BANDS_DIRECTION_X {
            n = p.x * 20.0;
        } else if bands_dir == NODE_WAVE_BANDS_DIRECTION_Y {
            n = p.y * 20.0;
        } else if bands_dir == NODE_WAVE_BANDS_DIRECTION_Z {
            n = p.z * 20.0;
        } else {
            /* NODE_WAVE_BANDS_DIRECTION_DIAGONAL */
            n = (p.x + p.y + p.z) * 10.0;
        }
    } else {
        /* NODE_WAVE_RINGS */
        let mut rp = p;
        if rings_dir == NODE_WAVE_RINGS_DIRECTION_X {
            rp *= make_float3(0.0, 1.0, 1.0);
        } else if rings_dir == NODE_WAVE_RINGS_DIRECTION_Y {
            rp *= make_float3(1.0, 0.0, 1.0);
        } else if rings_dir == NODE_WAVE_RINGS_DIRECTION_Z {
            rp *= make_float3(1.0, 1.0, 0.0);
        }
        /* else: NODE_WAVE_RINGS_DIRECTION_SPHERICAL */

        n = len(rp) * 20.0;
    }

    n += phase;

    if distortion != 0.0 {
        n += distortion * (noise_fbm(p * dscale, detail, droughness, 2.0, true) * 2.0 - 1.0);
    }

    if profile == NODE_WAVE_PROFILE_SIN {
        return 0.5 + 0.5 * sinf(n - M_PI_2_F);
    }
    if profile == NODE_WAVE_PROFILE_SAW {
        n /= M_2PI_F;
        return n - floorf(n);
    }
    /* NODE_WAVE_PROFILE_TRI */
    n /= M_2PI_F;
    fabsf(n - floorf(n + 0.5)) * 2.0
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_wave(stack: &mut SVMStack, node: &SVMNodeTexWave) {
    let co = stack_load_float3(stack, node.co);
    let scale: f32 = stack_load(stack, node.scale);
    let distortion: f32 = stack_load(stack, node.distortion);
    let detail: f32 = stack_load(stack, node.detail);
    let dscale: f32 = stack_load(stack, node.dscale);
    let droughness: f32 = stack_load(stack, node.droughness);
    let phase: f32 = stack_load(stack, node.phase);

    let f = svm_wave(
        node.wave_type,
        node.bands_direction,
        node.rings_direction,
        node.profile,
        co * scale,
        distortion,
        detail,
        dscale,
        droughness,
        phase,
    );

    if stack_valid(node.fac_offset) {
        stack_store_float(stack, node.fac_offset, f);
    }
    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, make_float3(f, f, f));
    }
}
