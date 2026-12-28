/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/color_util.h`.

use render_math::*;

use crate::svm::types::*;

pub fn svm_mix_blend(t: f32, col1: Float3, col2: Float3) -> Float3 {
    endvalue_preserving_mix(col1, col2, t)
}

pub fn svm_mix_add(t: f32, col1: Float3, col2: Float3) -> Float3 {
    col1 + t * col2
}

pub fn svm_mix_mul(t: f32, col1: Float3, col2: Float3) -> Float3 {
    col1 * (make_float3_f(1.0 - t) + t * col2)
}

pub fn svm_mix_screen(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let tm = 1.0 - t;
    let one = make_float3(1.0, 1.0, 1.0);
    let tm3 = make_float3(tm, tm, tm);

    one - (tm3 + t * (one - col2)) * (one - col1)
}

pub fn svm_mix_overlay(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let tm = 1.0 - t;

    let channel = |mut outcol: f32, col2: f32| {
        if outcol < 0.5 {
            outcol *= tm + 2.0 * t * col2;
        } else {
            outcol = 1.0 - (tm + 2.0 * t * (1.0 - col2)) * (1.0 - outcol);
        }
        outcol
    };

    make_float3(channel(col1.x, col2.x), channel(col1.y, col2.y), channel(col1.z, col2.z))
}

pub fn svm_mix_sub(t: f32, col1: Float3, col2: Float3) -> Float3 {
    col1 - t * col2
}

pub fn svm_mix_div(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let tm = 1.0 - t;

    let channel = |outcol: f32, col2: f32| {
        if col2 != 0.0 { tm * outcol + t * outcol / col2 } else { outcol }
    };

    make_float3(channel(col1.x, col2.x), channel(col1.y, col2.y), channel(col1.z, col2.z))
}

pub fn svm_mix_diff(t: f32, col1: Float3, col2: Float3) -> Float3 {
    interp(col1, fabs(col1 - col2), t)
}

pub fn svm_mix_exclusion(t: f32, col1: Float3, col2: Float3) -> Float3 {
    max(interp(col1, col1 + col2 - 2.0 * col1 * col2, t), zero_float3())
}

pub fn svm_mix_dark(t: f32, col1: Float3, col2: Float3) -> Float3 {
    interp(col1, min(col1, col2), t)
}

pub fn svm_mix_light(t: f32, col1: Float3, col2: Float3) -> Float3 {
    interp(col1, max(col1, col2), t)
}

pub fn svm_mix_dodge(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let channel = |mut outcol: f32, col2: f32| {
        if outcol != 0.0 {
            let mut tmp = 1.0 - t * col2;
            if tmp <= 0.0 {
                outcol = 1.0;
            } else {
                tmp = outcol / tmp;
                if tmp > 1.0 {
                    outcol = 1.0;
                } else {
                    outcol = tmp;
                }
            }
        }
        outcol
    };

    make_float3(channel(col1.x, col2.x), channel(col1.y, col2.y), channel(col1.z, col2.z))
}

pub fn svm_mix_burn(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let tm = 1.0 - t;

    let channel = |outcol: f32, col2: f32| {
        let mut tmp = tm + t * col2;
        if tmp <= 0.0 {
            0.0
        } else {
            tmp = 1.0 - (1.0 - outcol) / tmp;
            if tmp < 0.0 {
                0.0
            } else if tmp > 1.0 {
                1.0
            } else {
                tmp
            }
        }
    };

    make_float3(channel(col1.x, col2.x), channel(col1.y, col2.y), channel(col1.z, col2.z))
}

pub fn svm_mix_hue(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let mut outcol = col1;

    let hsv2 = rgb_to_hsv(col2);

    if hsv2.y != 0.0 {
        let mut hsv = rgb_to_hsv(outcol);
        hsv.x = hsv2.x;
        let tmp = hsv_to_rgb(hsv);

        outcol = interp(outcol, tmp, t);
    }

    outcol
}

pub fn svm_mix_sat(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let tm = 1.0 - t;

    let mut outcol = col1;

    let mut hsv = rgb_to_hsv(outcol);

    if hsv.y != 0.0 {
        let hsv2 = rgb_to_hsv(col2);

        hsv.y = tm * hsv.y + t * hsv2.y;
        outcol = hsv_to_rgb(hsv);
    }

    outcol
}

pub fn svm_mix_val(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let tm = 1.0 - t;

    let mut hsv = rgb_to_hsv(col1);
    let hsv2 = rgb_to_hsv(col2);

    hsv.z = tm * hsv.z + t * hsv2.z;

    hsv_to_rgb(hsv)
}

pub fn svm_mix_color(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let mut outcol = col1;
    let hsv2 = rgb_to_hsv(col2);

    if hsv2.y != 0.0 {
        let mut hsv = rgb_to_hsv(outcol);
        hsv.x = hsv2.x;
        hsv.y = hsv2.y;
        let tmp = hsv_to_rgb(hsv);

        outcol = interp(outcol, tmp, t);
    }

    outcol
}

pub fn svm_mix_soft(t: f32, col1: Float3, col2: Float3) -> Float3 {
    let tm = 1.0 - t;

    let one = make_float3(1.0, 1.0, 1.0);
    let scr = one - (one - col2) * (one - col1);

    tm * col1 + t * ((one - col1) * col2 * col1 + col1 * scr)
}

pub fn svm_mix_linear(t: f32, col1: Float3, col2: Float3) -> Float3 {
    col1 + t * (2.0 * col2 + make_float3(-1.0, -1.0, -1.0))
}

pub fn svm_mix_clamp(col: Float3) -> Float3 {
    saturate(col)
}

pub fn svm_mix(type_: NodeMix, t: f32, c1: Float3, c2: Float3) -> Float3 {
    match type_ {
        NODE_MIX_BLEND => svm_mix_blend(t, c1, c2),
        NODE_MIX_ADD => svm_mix_add(t, c1, c2),
        NODE_MIX_MUL => svm_mix_mul(t, c1, c2),
        NODE_MIX_SCREEN => svm_mix_screen(t, c1, c2),
        NODE_MIX_OVERLAY => svm_mix_overlay(t, c1, c2),
        NODE_MIX_SUB => svm_mix_sub(t, c1, c2),
        NODE_MIX_DIV => svm_mix_div(t, c1, c2),
        NODE_MIX_DIFF => svm_mix_diff(t, c1, c2),
        NODE_MIX_EXCLUSION => svm_mix_exclusion(t, c1, c2),
        NODE_MIX_DARK => svm_mix_dark(t, c1, c2),
        NODE_MIX_LIGHT => svm_mix_light(t, c1, c2),
        NODE_MIX_DODGE => svm_mix_dodge(t, c1, c2),
        NODE_MIX_BURN => svm_mix_burn(t, c1, c2),
        NODE_MIX_HUE => svm_mix_hue(t, c1, c2),
        NODE_MIX_SAT => svm_mix_sat(t, c1, c2),
        NODE_MIX_VAL => svm_mix_val(t, c1, c2),
        NODE_MIX_COL => svm_mix_color(t, c1, c2),
        NODE_MIX_SOFT => svm_mix_soft(t, c1, c2),
        NODE_MIX_LINEAR => svm_mix_linear(t, c1, c2),
        NODE_MIX_CLAMP => svm_mix_clamp(c1),
        _ => make_float3(0.0, 0.0, 0.0),
    }
}

pub fn svm_mix_clamped_factor(type_: NodeMix, t: f32, c1: Float3, c2: Float3) -> Float3 {
    let fac = saturatef(t);
    svm_mix(type_, fac, c1, c2)
}

pub fn svm_brightness_contrast(mut color: Float3, brightness: f32, contrast: f32) -> Float3 {
    let a = 1.0 + contrast;
    let b = brightness - contrast * 0.5;

    color.x = max(a * color.x + b, 0.0);
    color.y = max(a * color.y + b, 0.0);
    color.z = max(a * color.z + b, 0.0);

    color
}

pub fn svm_combine_color(type_: NodeCombSepColorType, color: Float3) -> Float3 {
    match type_ {
        NODE_COMBSEP_COLOR_HSV => hsv_to_rgb(color),
        NODE_COMBSEP_COLOR_HSL => hsl_to_rgb(color),
        /* NODE_COMBSEP_COLOR_RGB */
        _ => color,
    }
}

pub fn svm_separate_color(type_: NodeCombSepColorType, color: Float3) -> Float3 {
    match type_ {
        NODE_COMBSEP_COLOR_HSV => rgb_to_hsv(color),
        NODE_COMBSEP_COLOR_HSL => rgb_to_hsl(color),
        /* NODE_COMBSEP_COLOR_RGB */
        _ => color,
    }
}
