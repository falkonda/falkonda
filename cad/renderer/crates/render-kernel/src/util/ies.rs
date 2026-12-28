/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/util/ies.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;

/* IES Light */

#[inline]
#[allow(clippy::too_many_arguments)]
fn interpolate_ies_vertical(
    kg: &KernelGlobals,
    ofs: i32,
    wrap_vlow: bool,
    wrap_vhigh: bool,
    v: i32,
    v_num: i32,
    v_frac: f32,
    h: i32,
) -> f32 {
    /* Since lookups are performed in spherical coordinates, clamping the coordinates at the low end
     * of v (corresponding to the north pole) would result in artifacts. The proper way of dealing
     * with this would be to lookup the corresponding value on the other side of the pole, but since
     * the horizontal coordinates might be nonuniform, this would require yet another interpolation.
     * Therefore, the assumption is made that the light is going to be symmetrical, which means that
     * we can just take the corresponding value at the current horizontal coordinate. */

    let ies_lookup = |v: i32| kernel_data_fetch!(kg, ies, ofs + h * v_num + v);

    /* Look up the inner two points directly. */
    let c = ies_lookup(v + 1);
    let b = ies_lookup(v);
    /* Look up first point, or fall back to second point if not available. */
    let mut a = b;
    if v > 0 {
        a = ies_lookup(v - 1);
    } else if wrap_vlow {
        a = ies_lookup(1);
    }
    /* Look up last point, or fall back to third point if not available. */
    let mut d = c;
    if v + 2 < v_num {
        d = ies_lookup(v + 2);
    } else if wrap_vhigh {
        d = ies_lookup(v_num - 2);
    }

    cubic_interp(a, b, c, d, v_frac)
}

pub fn kernel_ies_interp(kg: &KernelGlobals, slot: i32, h_angle: f32, v_angle: f32) -> f32 {
    /* Find offset of the IES data in the table. */
    let mut ofs = __float_as_int(kernel_data_fetch!(kg, ies, slot));
    if ofs == -1 {
        return 100.0;
    }

    let h_num = __float_as_int(kernel_data_fetch!(kg, ies, ofs));
    ofs += 1;
    let v_num = __float_as_int(kernel_data_fetch!(kg, ies, ofs));
    ofs += 1;

    let lookup_angle_h = |h: i32| kernel_data_fetch!(kg, ies, ofs + h);
    let lookup_angle_v = |v: i32| kernel_data_fetch!(kg, ies, ofs + h_num + v);

    /* Check whether the angle is within the bounds of the IES texture. */
    let v_low = lookup_angle_v(0);
    let v_high = lookup_angle_v(v_num - 1);
    let h_low = lookup_angle_h(0);
    let h_high = lookup_angle_h(h_num - 1);
    if v_angle < v_low || v_angle >= v_high {
        return 0.0;
    }
    if h_angle < h_low || h_angle >= h_high {
        return 0.0;
    }

    /* If the texture covers the full 360° range horizontally, wrap around the lookup
     * to get proper cubic interpolation. Otherwise, just set the out-of-range values to zero.
     * Similar logic for V, but there we check the lower and upper wrap separately. */
    let wrap_h = h_low < 1e-7 && h_high > M_2PI_F - 1e-7;
    let wrap_vlow = v_low < 1e-7;
    let wrap_vhigh = v_high > M_PI_F - 1e-7;

    /* Lookup the angles to find the table position. */
    let mut h_i = 0;
    let mut v_i = 0;
    while lookup_angle_h(h_i + 1) < h_angle {
        h_i += 1;
    }
    while lookup_angle_v(v_i + 1) < v_angle {
        v_i += 1;
    }

    let h_frac = inverse_lerp(lookup_angle_h(h_i), lookup_angle_h(h_i + 1), h_angle);
    let v_frac = inverse_lerp(lookup_angle_v(v_i), lookup_angle_v(v_i + 1), v_angle);

    /* Skip forward to the actual intensity data. */
    let ofs = ofs + h_num + v_num;

    let vertical = |h: i32| interpolate_ies_vertical(kg, ofs, wrap_vlow, wrap_vhigh, v_i, v_num, v_frac, h);

    /* Interpolate the inner two points directly. */
    let b = vertical(h_i);
    let c = vertical(h_i + 1);
    /* Interpolate first point, or fall back to second point if not available. */
    let mut a = b;
    if h_i > 0 {
        a = vertical(h_i - 1);
    } else if wrap_h {
        /* The last entry (360°) equals the first one, so we need to wrap around to the one before. */
        a = vertical(h_num - 2);
    }
    /* Interpolate last point, or fall back to second point if not available. */
    let mut d = b;
    if h_i + 2 < h_num {
        d = vertical(h_i + 2);
    } else if wrap_h {
        /* Same logic here, wrap around to the second element if necessary. */
        d = vertical(1);
    }

    /* Cubic interpolation can result in negative values, so get rid of them. */
    max(cubic_interp(a, b, c, d, h_frac), 0.0)
}
