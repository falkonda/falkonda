/* SPDX-FileCopyrightText: 2004 NVIDIA Corporation
 * SPDX-FileCopyrightText: 2008-2014 Larry Gritz
 * SPDX-FileCopyrightText: 2009-2014 Sony Pictures Imageworks Inc., et al.
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Changed: ported to Rust. */

//! Port of `util/math_fast.h`. Adapted there from OpenImageIO.
//!
//! The functions named "fast_*" provide a set of replacements to `libm` that
//! are much faster at the expense of some accuracy and robust handling of
//! extreme values. Some functions are fast_safe_*, which is both a faster approximation as
//! well as clamped input domain to ensure no NaN, Inf, or divide by zero.

#![allow(clippy::excessive_precision, clippy::approx_constant)]

use crate::math_base::*;
use crate::math_float4::{__float4_as_int4, __int4_as_float4, madd};
use crate::overload::{clamp, len, min};
use crate::types_float3::Float3;
use crate::types_float4::{Float4, make_float4_f};
use crate::types_int4::Int4;

/// `madd4(float4, float4, float4)`
#[inline(always)]
pub fn madd4(a: Float4, b: Float4, c: Float4) -> Float4 {
    a * b + c
}

/// Round to nearest integer, returning as an int.
#[inline(always)]
pub fn fast_rint(x: f32) -> i32 {
    float_to_int_nearest(x)
}

/// The argument reduction of `fast_sinf` and `fast_cosf`: the number of half turns, and the rest.
#[inline(always)]
fn reduce_half_turns(mut x: f32) -> (i32, f32) {
    let q = fast_rint(x * M_1_PI_F);
    let qf = q as f32;
    x = madd(qf, -0.78515625 * 4.0, x);
    x = madd(qf, -0.00024187564849853515625 * 4.0, x);
    x = madd(qf, -3.7747668102383613586e-08 * 4.0, x);
    x = madd(qf, -1.2816720341285448015e-12 * 4.0, x);
    x = M_PI_2_F - (M_PI_2_F - x); /* Crush denormals */
    (q, x)
}

/// The sine polynomial; `x` with its sign already turned, `s = x * x`.
#[inline(always)]
fn sin_polynomial(x: f32, s: f32) -> f32 {
    let mut u = 2.6083159809786593541503e-06;
    u = madd(u, s, -0.0001981069071916863322258);
    u = madd(u, s, 0.00833307858556509017944336);
    u = madd(u, s, -0.166666597127914428710938);
    madd(s, u * x, x)
}

/// Polynomial from SLEEF's sincosf, max error is
/// 4.33127e-07 over [-2pi,2pi] (98% of values are "exact").
#[inline(always)]
fn cos_polynomial(s: f32) -> f32 {
    let mut u = -2.71811842367242206819355e-07;
    u = madd(u, s, 2.47990446951007470488548e-05);
    u = madd(u, s, -0.00138888787478208541870117);
    u = madd(u, s, 0.0416666641831398010253906);
    u = madd(u, s, -0.5);
    madd(u, s, 1.0)
}

/// Very accurate argument reduction from SLEEF,
/// starts failing around x=262000
///
/// Results on: [-2pi,2pi].
///
/// Examined 2173837240 values of sin: 0.00662760244 avg ULP diff, 2 max ULP,
/// 1.19209e-07 max error
#[inline]
pub fn fast_sinf(x: f32) -> f32 {
    let (q, mut x) = reduce_half_turns(x);
    let s = x * x;
    if (q & 1) != 0 {
        x = -x;
    }
    /* For large x, the argument reduction can fail and the polynomial can be
     * evaluated with arguments outside the valid internal. Just clamp the bad
     * values away. */
    clamp(sin_polynomial(x, s), -1.0, 1.0)
}

#[inline]
pub fn fast_cosf(x: f32) -> f32 {
    /* Same argument reduction as fast_sinf(). */
    let (q, x) = reduce_half_turns(x);
    let s = x * x;
    let mut u = cos_polynomial(s);
    if (q & 1) != 0 {
        u = -u;
    }
    clamp(u, -1.0, 1.0)
}

#[inline]
pub fn fast_sincosf(x: f32, sine: &mut f32, cosine: &mut f32) {
    /* Same argument reduction as fast_sin. */
    let (q, mut x) = reduce_half_turns(x);
    let s = x * x;
    /* NOTE: same exact polynomials as fast_sinf() and fast_cosf() above. */
    if (q & 1) != 0 {
        x = -x;
    }
    let su = sin_polynomial(x, s);
    let mut cu = cos_polynomial(s);
    if (q & 1) != 0 {
        cu = -cu;
    }
    *sine = clamp(su, -1.0, 1.0);
    *cosine = clamp(cu, -1.0, 1.0);
}

/// NOTE: this approximation is only valid on [-8192.0,+8192.0], it starts
/// becoming really poor outside of this range because the reciprocal amplifies
/// errors.
#[inline]
pub fn fast_tanf(mut x: f32) -> f32 {
    /* Derived from SLEEF implementation.
     *
     * Note that we cannot apply the "denormal crush" trick everywhere because
     * we sometimes need to take the reciprocal of the polynomial
     */
    let q = fast_rint(x * 2.0 * M_1_PI_F);
    let qf = q as f32;
    x = madd(qf, -0.78515625 * 2.0, x);
    x = madd(qf, -0.00024187564849853515625 * 2.0, x);
    x = madd(qf, -3.7747668102383613586e-08 * 2.0, x);
    x = madd(qf, -1.2816720341285448015e-12 * 2.0, x);
    if (q & 1) == 0 {
        /* Crush denormals (only if we aren't inverting the result later). */
        x = M_PI_4_F - (M_PI_4_F - x);
    }
    let s = x * x;
    let mut u = 0.00927245803177356719970703;
    u = madd(u, s, 0.00331984995864331722259521);
    u = madd(u, s, 0.0242998078465461730957031);
    u = madd(u, s, 0.0534495301544666290283203);
    u = madd(u, s, 0.133383005857467651367188);
    u = madd(u, s, 0.333331853151321411132812);
    u = madd(s, u * x, x);
    if (q & 1) != 0 {
        u = -1.0 / u;
    }
    u
}

/// Fast, approximate sin(x*M_PI) with maximum absolute error of 0.000918954611.
///
/// Adapted from <http://devmaster.net/posts/9648/fast-and-accurate-sine-cosine#comment-76773>
#[inline]
#[allow(non_snake_case)]
pub fn fast_sinpif(x: f32) -> f32 {
    /* Fast trick to strip the integral part off, so our domain is [-1, 1]. */
    let z = x - ((x + 25165824.0) - 25165824.0);
    let y = z - z * fabsf(z);
    const Q: f32 = 3.10396624;
    const P: f32 = 3.584135056; /* P = 16-4*Q */
    y * (Q + P * fabsf(y))
}

/// Fast approximate cos(x*M_PI) with ~0.1% absolute error.
#[inline(always)]
pub fn fast_cospif(x: f32) -> f32 {
    fast_sinpif(x + 0.5)
}

#[inline]
pub fn fast_acosf(x: f32) -> f32 {
    let f = fabsf(x);
    /* clamp and crush denormals. */
    let m = if f < 1.0 { 1.0 - (1.0 - f) } else { 1.0 };
    /* Based on http://www.pouet.net/topic.php?which=9132&page=2
     * 15.2007108 avg ULP diff, 4492 max ULP, 4.51803e-05 max error */
    let a = sqrtf(1.0 - m) * (1.5707963267 + m * (-0.213300989 + m * (0.077980478 + m * -0.02164095)));
    if x < 0.0 { M_PI_F - a } else { a }
}

#[inline]
pub fn fast_asinf(x: f32) -> f32 {
    /* Based on acosf approximation above.
     * Max error is 4.51133e-05 (ULPS are higher because we are consistently off
     * by a little amount). */
    let f = fabsf(x);
    /* Clamp and crush denormals. */
    let m = if f < 1.0 { 1.0 - (1.0 - f) } else { 1.0 };
    let a = M_PI_2_F - sqrtf(1.0 - m) * (1.5707963267 + m * (-0.213300989 + m * (0.077980478 + m * -0.02164095)));
    copysignf(a, x)
}

#[inline]
pub fn fast_atanf(x: f32) -> f32 {
    let a = fabsf(x);
    let k = if a > 1.0 { 1.0 / a } else { a };
    let s = 1.0 - (1.0 - k); /* Crush denormals. */
    let t = s * s;
    /* http://mathforum.org/library/drmath/view/62672.html
     * 6.55651e-06 max error */
    let mut r = s * madd(0.43157974, t, 1.0) / madd(madd(0.05831938, t, 0.76443945), t, 1.0);
    if a > 1.0 {
        r = M_PI_2_F - r;
    }
    copysignf(r, x)
}

#[inline]
pub fn fast_atan2f(y: f32, x: f32) -> f32 {
    /* Based on atan approximation above.
     *
     * The special cases around 0 and infinity were tested explicitly.
     *
     * The only case not handled correctly is x=NaN,y=0 which returns 0 instead
     * of nan.
     */
    let a = fabsf(x);
    let b = fabsf(y);

    let k = if b == 0.0 {
        0.0
    } else if a == b {
        1.0
    } else if b > a {
        a / b
    } else {
        b / a
    };
    let s = 1.0 - (1.0 - k); /* Crush denormals */
    let t = s * s;

    let mut r = s * madd(0.43157974, t, 1.0) / madd(madd(0.05831938, t, 0.76443945), t, 1.0);

    if b > a {
        /* Account for arg reduction. */
        r = M_PI_2_F - r;
    }
    /* Test sign bit of x. */
    if __float_as_uint(x) & 0x80000000 != 0 {
        r = M_PI_F - r;
    }
    copysignf(r, y)
}

/// Same as precise_angle, but using fast_atan2f. Still much better that acos(dot(a, b)).
#[inline(always)]
pub fn vector_angle(a: Float3, b: Float3) -> f32 {
    2.0 * fast_atan2f(len(a - b), len(a + b))
}

#[inline(always)]
pub const fn floor_log2f(x: f32) -> i32 {
    (__float_as_uint(x) >> 23) as i32 - 127
}

/// Based on: <https://github.com/LiraNuna/glsl-sse2/blob/master/source/vec4.h>
#[inline]
pub fn fast_log2f(mut x: f32) -> f32 {
    /* NOTE: clamp to avoid special cases and make result "safe" from large
     * negative values/NAN's. */
    x = clamp(x, FLT_MIN, FLT_MAX);
    let bits = __float_as_uint(x);
    let exponent = floor_log2f(x);
    let f = __uint_as_float((bits & 0x007FFFFF) | 0x3f800000) - 1.0;
    /* 0.0797524457 avg ULP diff, 3713596 max ULP, 7.62939e-06 max error. */
    let f2 = f * f;
    let f4 = f2 * f2;
    let mut hi = madd(f, -0.00931049621349, 0.05206469089414);
    let mut lo = madd(f, 0.47868480909345, -0.72116591947498);
    hi = madd(f, hi, -0.13753123777116);
    hi = madd(f, hi, 0.24187369696082);
    hi = madd(f, hi, -0.34730547155299);
    lo = madd(f, lo, 1.442689881667200);
    ((f4 * hi) + (f * lo)) + exponent as f32
}

#[inline(always)]
pub fn fast_logf(x: f32) -> f32 {
    /* 0.313865375 avg ULP diff, 5148137 max ULP, 7.62939e-06 max error. */
    fast_log2f(x) * M_LN2_F
}

#[inline(always)]
pub fn fast_log10(x: f32) -> f32 {
    /* 0.631237033 avg ULP diff, 4471615 max ULP, 3.8147e-06 max error. */
    fast_log2f(x) * M_LN2_F / M_LN10_F
}

#[inline]
pub fn fast_logb(mut x: f32) -> f32 {
    /* Don't bother with denormals. */
    x = fabsf(x);
    x = clamp(x, FLT_MIN, FLT_MAX);
    floor_log2f(x) as f32
}

#[inline]
pub fn fast_exp2f(mut x: f32) -> f32 {
    /* Clamp to safe range for final addition. */
    x = clamp(x, -126.0, 126.0);
    /* Range reduction. */
    let m = float_to_int(x);
    x -= m as f32;
    x = 1.0 - (1.0 - x); /* Crush denormals (does not affect max ULPS!). */
    /* 5th degree polynomial generated with sollya
     * Examined 2247622658 values of exp2 on [-126,126]: 2.75764912 avg ULP diff,
     * 232 max ULP. */
    let mut r = 1.33336498402e-3;
    r = madd(x, r, 9.810352697968e-3);
    r = madd(x, r, 5.551834031939e-2);
    r = madd(x, r, 0.2401793301105);
    r = madd(x, r, 0.693144857883);
    r = madd(x, r, 1.0);
    /* Multiply by 2 ^ m by adding in the exponent. */
    __uint_as_float(__float_as_uint(r).wrapping_add((m as u32) << 23))
}

#[inline(always)]
pub fn fast_expf(x: f32) -> f32 {
    /* 2.6666452 avg ULP diff, 230 max ULP. */
    fast_exp2f(x / M_LN2_F)
}

/// Rounds to the nearest power of two where `fast_exp2f` cuts off: not the same bits.
#[inline]
pub fn fast_exp2f4(mut x: Float4) -> Float4 {
    let one = make_float4_f(1.0);
    let limit = make_float4_f(126.0);
    x = clamp(x, -limit, limit);
    let m = Int4::from(x);
    x = one - (one - (x - Float4::from(m)));
    let mut r = make_float4_f(1.33336498402e-3);
    r = madd4(x, r, make_float4_f(9.810352697968e-3));
    r = madd4(x, r, make_float4_f(5.551834031939e-2));
    r = madd4(x, r, make_float4_f(0.2401793301105));
    r = madd4(x, r, make_float4_f(0.693144857883));
    r = madd4(x, r, make_float4_f(1.0));
    __int4_as_float4(__float4_as_int4(r) + (m << 23))
}

#[inline(always)]
pub fn fast_expf4(x: Float4) -> Float4 {
    fast_exp2f4(x / M_LN2_F)
}

#[inline(always)]
pub fn fast_exp10(x: f32) -> f32 {
    /* 2.71732409 avg ULP diff, 232 max ULP. */
    fast_exp2f(x * M_LN10_F / M_LN2_F)
}

#[inline(always)]
pub fn fast_expm1f(mut x: f32) -> f32 {
    if fabsf(x) < 1e-5 {
        x = 1.0 - (1.0 - x); /* Crush denormals. */
        return madd(0.5, x * x, x);
    }
    fast_expf(x) - 1.0
}

#[inline]
pub fn fast_sinhf(x: f32) -> f32 {
    let mut a = fabsf(x);
    if a > 1.0 {
        /* 33.6886442 avg ULP diff, 178 max ULP. */
        let e = fast_expf(a);
        return copysignf(0.5 * e - 0.5 / e, x);
    }
    a = 1.0 - (1.0 - a); /* Crush denorms. */
    let a2 = a * a;
    /* Degree 7 polynomial generated with sollya. */
    /* Examined 2130706434 values of sinh on [-1,1]: 1.19209e-07 max error. */
    let mut r = 2.03945513931e-4;
    r = madd(r, a2, 8.32990277558e-3);
    r = madd(r, a2, 0.1666673421859);
    r = madd(r * a, a2, a);
    copysignf(r, x)
}

#[inline(always)]
pub fn fast_coshf(x: f32) -> f32 {
    /* 1.78256726 avg ULP diff, 178 max ULP. */
    let e = fast_expf(fabsf(x));
    0.5 * e + 0.5 / e
}

#[inline(always)]
pub fn fast_tanhf(x: f32) -> f32 {
    /* 3.12924e-06 max error. */
    /* NOTE: ULP error is high because of sub-optimal handling around the origin. */
    let e = fast_expf(2.0 * fabsf(x));
    copysignf(1.0 - 2.0 / (1.0 + e), x)
}

#[inline]
pub fn fast_safe_powf(x: f32, y: f32) -> f32 {
    if y == 0.0 {
        return 1.0; /* x^1=1 */
    }
    if x == 0.0 {
        return 0.0; /* 0^y=0 */
    }
    let mut sign = 1.0;
    if x < 0.0 {
        /* if x is negative, only deal with integer powers
         * powf returns NaN for non-integers, we will return 0 instead.
         */
        let ybits = __float_as_int(y) & 0x7fffffff;
        if ybits >= 0x4b800000 {
            /* always even int, keep positive */
        } else if ybits >= 0x3f800000 {
            /* Bigger than 1, check. */
            let k = (ybits >> 23) - 127; /* Get exponent. */
            let j = ybits >> (23 - k); /* Shift out possible fractional bits. */
            if (j << (23 - k)) == ybits {
                /* rebuild number and check for a match. */
                /* +1 for even, -1 for odd. */
                sign = __int_as_float(0x3f800000 | (j << 31));
            } else {
                /* Not an integer. */
                return 0.0;
            }
        } else {
            /* Not an integer. */
            return 0.0;
        }
    }
    sign * fast_exp2f(y * fast_log2f(fabsf(x)))
}

#[inline(always)]
pub fn fast_erff(x: f32) -> f32 {
    /* Examined 1082130433 values of erff on [0,4]: 1.93715e-06 max error. */
    /* Abramowitz and Stegun, 7.1.28. */
    let a1 = 0.0705230784;
    let a2 = 0.0422820123;
    let a3 = 0.0092705272;
    let a4 = 0.0001520143;
    let a5 = 0.0002765672;
    let a6 = 0.0000430638;
    let a = fabsf(x);
    if a >= 12.3 {
        return copysignf(1.0, x);
    }
    let b = 1.0 - (1.0 - a); /* Crush denormals. */
    let r = madd(madd(madd(madd(madd(madd(a6, b, a5), b, a4), b, a3), b, a2), b, a1), b, 1.0);
    let s = r * r; /* ^2 */
    let t = s * s; /* ^4 */
    let u = t * t; /* ^8 */
    let v = u * u; /* ^16 */
    copysignf(1.0 - 1.0 / v, x)
}

#[inline(always)]
pub fn fast_erfcf(x: f32) -> f32 {
    /* Examined 2164260866 values of erfcf on [-4,4]: 1.90735e-06 max error. */
    1.0 - fast_erff(x)
}

#[inline(always)]
pub fn fast_ierff(x: f32) -> f32 {
    /* From: Approximating the `erfinv` function by Mike Giles. */
    /* To avoid trouble at the limit, clamp input to 1-epsilon. */
    let a = min(fabsf(x), 0.99999994);
    let mut w = -fast_logf((1.0 - a) * (1.0 + a));
    let mut p;
    if w < 5.0 {
        w -= 2.5;
        p = 2.81022636e-08;
        p = madd(p, w, 3.43273939e-07);
        p = madd(p, w, -3.5233877e-06);
        p = madd(p, w, -4.39150654e-06);
        p = madd(p, w, 0.00021858087);
        p = madd(p, w, -0.00125372503);
        p = madd(p, w, -0.00417768164);
        p = madd(p, w, 0.246640727);
        p = madd(p, w, 1.50140941);
    } else {
        w = sqrtf(w) - 3.0;
        p = -0.000200214257;
        p = madd(p, w, 0.000100950558);
        p = madd(p, w, 0.00134934322);
        p = madd(p, w, -0.00367342844);
        p = madd(p, w, 0.00573950773);
        p = madd(p, w, -0.0076224613);
        p = madd(p, w, 0.00943887047);
        p = madd(p, w, 1.00167406);
        p = madd(p, w, 2.83297682);
    }
    p * x
}

/// Fast inverse cube root for positive x, with two Newton iterations to improve accuracy.
#[inline(always)]
pub fn fast_inv_cbrtf(x: f32) -> f32 {
    /* Constant is roughly `cbrt(2^127)`, but tweaked a bit to balance the error across the entire
     * range. The exact value is not critical. */
    let mut y = __int_as_float(0x54a24242 - __float_as_int(x) / 3);
    y = (2.0 / 3.0) * y + 1.0 / (3.0 * y * y * x);
    y = (2.0 / 3.0) * y + 1.0 / (3.0 * y * y * x);
    y
}
