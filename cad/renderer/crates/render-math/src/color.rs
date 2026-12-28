/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/color.h`.

use crate::math_base::*;
use crate::math_float3::one_float3;
use crate::math_float4::{cast_float4, madd};
use crate::math_int4::cast_int4;
use crate::overload::*;
use crate::types_float3::{Float3, make_float3};
use crate::types_float4::{Float4, make_float4, make_float4_f};
use crate::types_int4::{Int4, make_int4_i};
use crate::types_spectrum::Spectrum;
use crate::types_uchar4::{Uchar4, make_uchar4};

#[inline]
pub fn color_float_to_byte(c: Float3) -> Uchar4 {
    make_uchar4(float_to_byte(c.x), float_to_byte(c.y), float_to_byte(c.z), 0)
}

#[inline]
pub fn color_float4_to_uchar4(c: Float4) -> Uchar4 {
    make_uchar4(float_to_byte(c.x), float_to_byte(c.y), float_to_byte(c.z), float_to_byte(c.w))
}

#[inline(always)]
pub fn color_byte_to_float(c: Uchar4) -> Float3 {
    make_float3(c.x as f32 * (1.0 / 255.0), c.y as f32 * (1.0 / 255.0), c.z as f32 * (1.0 / 255.0))
}

#[inline(always)]
pub fn color_uchar4_to_float4(c: Uchar4) -> Float4 {
    make_float4(
        c.x as f32 * (1.0 / 255.0),
        c.y as f32 * (1.0 / 255.0),
        c.z as f32 * (1.0 / 255.0),
        c.w as f32 * (1.0 / 255.0),
    )
}

#[inline]
pub fn color_srgb_to_linear(c: f32) -> f32 {
    if c < 0.04045 {
        return if c < 0.0 { 0.0 } else { c * (1.0 / 12.92) };
    }
    powf((c + 0.055) * (1.0 / 1.055), 2.4)
}

#[inline]
pub fn color_linear_to_srgb(c: f32) -> f32 {
    if c < 0.0031308 {
        return if c < 0.0 { 0.0 } else { c * 12.92 };
    }
    1.055 * powf(c, 1.0 / 2.4) - 0.055
}

#[inline]
pub fn rgb_to_hsv(rgb: Float3) -> Float3 {
    let mut h;
    let s;

    let cmax = fmaxf(rgb.x, fmaxf(rgb.y, rgb.z));
    let cmin = min(rgb.x, min(rgb.y, rgb.z));
    let cdelta = cmax - cmin;

    let v = cmax;

    if cmax != 0.0 {
        s = cdelta / cmax;
    } else {
        s = 0.0;
    }

    if s != 0.0 {
        let cmax3 = make_float3(cmax, cmax, cmax);
        let c = (cmax3 - rgb) / cdelta;

        if rgb.x == cmax {
            h = c.z - c.y;
        } else if rgb.y == cmax {
            h = 2.0 + c.x - c.z;
        } else {
            h = 4.0 + c.y - c.x;
        }

        h /= 6.0;

        if h < 0.0 {
            h += 1.0;
        }
    } else {
        h = 0.0;
    }

    make_float3(h, s, v)
}

#[inline]
pub fn hsv_to_rgb(hsv: Float3) -> Float3 {
    let mut h = hsv.x;
    let s = hsv.y;
    let v = hsv.z;

    if s != 0.0 {
        if h == 1.0 {
            h = 0.0;
        }

        h *= 6.0;
        let i = floorf(h);
        let f = h - i;
        let p = v * (1.0 - s);
        let q = v * (1.0 - (s * f));
        let t = v * (1.0 - (s * (1.0 - f)));

        if i == 0.0 {
            make_float3(v, t, p)
        } else if i == 1.0 {
            make_float3(q, v, p)
        } else if i == 2.0 {
            make_float3(p, v, t)
        } else if i == 3.0 {
            make_float3(p, q, v)
        } else if i == 4.0 {
            make_float3(t, p, v)
        } else {
            make_float3(v, p, q)
        }
    } else {
        make_float3(v, v, v)
    }
}

#[inline]
pub fn rgb_to_hsl(rgb: Float3) -> Float3 {
    let mut h;
    let s;

    let cmax = fmaxf(rgb.x, fmaxf(rgb.y, rgb.z));
    let cmin = min(rgb.x, min(rgb.y, rgb.z));
    let l = min(1.0, (cmax + cmin) / 2.0);

    if cmax == cmin {
        h = 0.0; /* achromatic */
        s = 0.0;
    } else {
        let cdelta = cmax - cmin;
        s = if l > 0.5 { cdelta / (2.0 - cmax - cmin) } else { cdelta / (cmax + cmin) };
        if cmax == rgb.x {
            h = (rgb.y - rgb.z) / cdelta + (if rgb.y < rgb.z { 6.0 } else { 0.0 });
        } else if cmax == rgb.y {
            h = (rgb.z - rgb.x) / cdelta + 2.0;
        } else {
            h = (rgb.x - rgb.y) / cdelta + 4.0;
        }
    }
    h /= 6.0;

    make_float3(h, s, l)
}

#[inline]
pub fn hsl_to_rgb(hsl: Float3) -> Float3 {
    let h = hsl.x;
    let s = hsl.y;
    let l = hsl.z;

    let mut nr = fabsf(h * 6.0 - 3.0) - 1.0;
    let mut ng = 2.0 - fabsf(h * 6.0 - 2.0);
    let mut nb = 2.0 - fabsf(h * 6.0 - 4.0);

    nr = clamp(nr, 0.0, 1.0);
    nb = clamp(nb, 0.0, 1.0);
    ng = clamp(ng, 0.0, 1.0);

    let chroma = (1.0 - fabsf(2.0 * l - 1.0)) * s;

    make_float3((nr - 0.5) * chroma + l, (ng - 0.5) * chroma + l, (nb - 0.5) * chroma + l)
}

#[inline]
#[allow(non_snake_case)]
pub fn xyY_to_xyz(x: f32, y: f32, Y: f32) -> Float3 {
    let X = if y != 0.0 { (x / y) * Y } else { 0.0 };
    let Z = if y != 0.0 && Y != 0.0 { (1.0 - x - y) / y * Y } else { 0.0 };

    make_float3(X, Y, Z)
}

/// Calculate initial guess for arg^exp based on float representation
/// This method gives a constant bias,
/// which can be easily compensated by multiplication with bias_coeff.
/// Gives better results for exponents near 1 (e. g. 4/5).
/// exp = exponent, encoded as uint32_t
/// e2coeff = 2^(127/exponent - 127) * bias_coeff^(1/exponent), encoded as uint32_t
#[inline(always)]
pub fn fastpow_sse2<const EXP: u32, const E2COEFF: u32>(arg: Float4) -> Float4 {
    let mut ret = arg * cast_int4(make_int4_i(E2COEFF as i32));
    ret = Float4::from(cast_float4(ret));
    ret = ret * cast_int4(make_int4_i(EXP as i32));
    cast_int4(Int4::from(ret))
}

/// Improve x ^ 1.0f/5.0f solution with Newton-Raphson method
#[inline(always)]
pub fn improve_5throot_solution_sse2(old_result: Float4, x: Float4) -> Float4 {
    let approx2 = old_result * old_result;
    let approx4 = approx2 * approx2;
    let t = x / approx4;
    let summ = madd(make_float4_f(4.0), old_result, t);
    summ * make_float4_f(1.0 / 5.0)
}

/// Calculate powf(x, 2.4). Working domain: 1e-10 < x < 1e+10
#[inline(always)]
pub fn fastpow24_sse2(arg: Float4) -> Float4 {
    /* Calculate x^4/5, coefficient 0.994 was constructed manually to minimize avg error */
    /* 0x3F4CCCCD = 4/5 */
    /* 0x4F55A7FB = 2^(127/(4/5) - 127) * 0.994^(1/(4/5)) */
    /* error max = 0.17  avg = 0.0018    |avg| = 0.05 */
    let mut x = fastpow_sse2::<0x3F4CCCCD, 0x4F55A7FB>(arg);
    let arg2 = arg * arg;
    let arg4 = arg2 * arg2;

    /* error max = 0.018     avg = 0.0031    |avg| = 0.0031 */
    x = improve_5throot_solution_sse2(x, arg4);
    /* error max = 0.00021   avg = 1.6e-05   |avg| = 1.6e-05 */
    x = improve_5throot_solution_sse2(x, arg4);
    /* error max = 6.1e-07   avg = 5.2e-08   |avg| = 1.1e-07 */
    x = improve_5throot_solution_sse2(x, arg4);

    x * (x * x)
}

/// Not the same bits as `color_srgb_to_linear`, which uses the library's `powf`.
#[inline]
pub fn color_srgb_to_linear_sse2(c: Float4) -> Float4 {
    let cmp = c.cmplt(make_float4_f(0.04045));
    let lt = max(c * make_float4_f(1.0 / 12.92), make_float4_f(0.0));
    let gtebase = (c + make_float4_f(0.055)) * make_float4_f(1.0 / 1.055); /* fma */
    let gte = fastpow24_sse2(gtebase);
    select(cmp, lt, gte)
}

#[inline]
pub fn color_srgb_to_linear_v3(c: Float3) -> Float3 {
    make_float3(color_srgb_to_linear(c.x), color_srgb_to_linear(c.y), color_srgb_to_linear(c.z))
}

#[inline]
pub fn color_linear_to_srgb_v3(c: Float3) -> Float3 {
    make_float3(color_linear_to_srgb(c.x), color_linear_to_srgb(c.y), color_linear_to_srgb(c.z))
}

#[inline]
pub fn color_linear_to_srgb_v4(c: Float4) -> Float4 {
    make_float4(color_linear_to_srgb(c.x), color_linear_to_srgb(c.y), color_linear_to_srgb(c.z), c.w)
}

#[inline]
pub fn color_srgb_to_linear_v4(c: Float4) -> Float4 {
    let mut r = color_srgb_to_linear_sse2(c);
    r.w = c.w;
    r
}

#[inline]
pub fn color_highlight_compress(mut color: Float3, variance: Option<&mut Float3>) -> Float3 {
    color += one_float3();
    if let Some(variance) = variance {
        *variance *= sqr(one_float3() / color);
    }
    log(color)
}

#[inline]
pub fn color_highlight_uncompress(color: Float3) -> Float3 {
    exp(color) - one_float3()
}

/* Color division */

#[inline(always)]
pub fn safe_invert_color(a: Spectrum) -> Spectrum {
    let f = |v: f32| if v != 0.0 { 1.0 / v } else { 0.0 };
    Float3 { x: f(a.x), y: f(a.y), z: f(a.z), w: a.w }
}

/// Returns `a/b`, and replace the channel value with `fallback` if `b == 0`.
#[inline(always)]
pub fn safe_divide_color(a: Spectrum, b: Spectrum, fallback: f32) -> Spectrum {
    let f = |a: f32, b: f32| if b != 0.0 { a / b } else { fallback };
    Float3 { x: f(a.x, b.x), y: f(a.y, b.y), z: f(a.z, b.z), w: a.w }
}

#[inline(always)]
pub fn safe_divide_even_color(a: Float3, b: Float3) -> Float3 {
    let mut x = if b.x != 0.0 { a.x / b.x } else { 0.0 };
    let mut y = if b.y != 0.0 { a.y / b.y } else { 0.0 };
    let mut z = if b.z != 0.0 { a.z / b.z } else { 0.0 };

    /* try to get gray even if b is zero */
    if b.x == 0.0 {
        if b.y == 0.0 {
            x = z;
            y = z;
        } else if b.z == 0.0 {
            x = y;
            z = y;
        } else {
            x = 0.5 * (y + z);
        }
    } else if b.y == 0.0 {
        if b.z == 0.0 {
            y = x;
            z = x;
        } else {
            y = 0.5 * (x + z);
        }
    } else if b.z == 0.0 {
        z = 0.5 * (x + y);
    }

    make_float3(x, y, z)
}
