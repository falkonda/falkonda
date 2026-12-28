/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/ramp_util.h`.

use render_math::*;

/* NOTE: svm_ramp.h, svm_ramp_util.h and node_ramp_util.h must stay consistent */

pub fn rgb_ramp_lookup(
    ramp: &[PackedFloat3],
    mut f: f32,
    interpolate: bool,
    extrapolate: bool,
    table_size: i32,
) -> Float3 {
    let ramp = |i: i32| Float3::from(ramp[i as usize]);
    if (f < 0.0 || f > 1.0) && extrapolate {
        let t0;
        let dy;
        if f < 0.0 {
            t0 = ramp(0);
            dy = t0 - ramp(1);
            f = -f;
        } else {
            t0 = ramp(table_size - 1);
            dy = t0 - ramp(table_size - 2);
            f -= 1.0;
        }
        return t0 + dy * f * (table_size - 1) as f32;
    }

    f = clamp(f, 0.0, 1.0) * (table_size - 1) as f32;

    /* clamp int as well in case of NaN */
    let i = clamp(float_to_int(f), 0, table_size - 1);
    let t = f - i as f32;

    let mut result = ramp(i);

    if interpolate && t > 0.0 {
        result = (1.0 - t) * result + t * ramp(i + 1);
    }

    result
}

pub fn float_ramp_lookup(ramp: &[f32], mut f: f32, interpolate: bool, extrapolate: bool, table_size: i32) -> f32 {
    let ramp = |i: i32| ramp[i as usize];
    if (f < 0.0 || f > 1.0) && extrapolate {
        let t0;
        let dy;
        if f < 0.0 {
            t0 = ramp(0);
            dy = t0 - ramp(1);
            f = -f;
        } else {
            t0 = ramp(table_size - 1);
            dy = t0 - ramp(table_size - 2);
            f -= 1.0;
        }
        return t0 + dy * f * (table_size - 1) as f32;
    }

    f = clamp(f, 0.0, 1.0) * (table_size - 1) as f32;

    /* clamp int as well in case of NaN */
    let i = clamp(float_to_int(f), 0, table_size - 1);
    let t = f - i as f32;

    let mut result = ramp(i);

    if interpolate && t > 0.0 {
        result = (1.0 - t) * result + t * ramp(i + 1);
    }

    result
}
