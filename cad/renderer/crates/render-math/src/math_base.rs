/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_base.h`.

/* `x.sin()` and the like, where there is no `std`. */
#[cfg(target_arch = "nvptx64")]
pub use crate::no_std::{f32::Real as _, f64::Real as _};
use crate::overload::{EnsureFinite, IsZero, IsfiniteSafe, MakeZero, MinMax, clamp, max, min, sqr};

/* Float Pi variations */

pub const FLT_MAX: f32 = f32::MAX;
pub const FLT_MIN: f32 = f32::MIN_POSITIVE;
pub const FLT_EPSILON: f32 = f32::EPSILON;

/// `pi`
pub const M_PI_F: f32 = core::f32::consts::PI;
/// `pi/2`
pub const M_PI_2_F: f32 = core::f32::consts::FRAC_PI_2;
/// `pi/4`
pub const M_PI_4_F: f32 = core::f32::consts::FRAC_PI_4;
/// `1/pi`
pub const M_1_PI_F: f32 = core::f32::consts::FRAC_1_PI;
/// `2/pi`
pub const M_2_PI_F: f32 = core::f32::consts::FRAC_2_PI;
/// `1/(2*pi)`
pub const M_1_2PI_F: f32 = 0.159_154_943_091_895_3;
/// `1/(4*pi)`
pub const M_1_4PI_F: f32 = 0.079_577_471_545_947_6;
/// `sqrt(pi/8)`
pub const M_SQRT_PI_8_F: f32 = 0.626_657_068_657_750_1;
/// `ln(2*pi)`
pub const M_LN_2PI_F: f32 = 1.837_877_066_409_345_4;
/// `2*pi`
pub const M_2PI_F: f32 = core::f32::consts::TAU;
/// `4*pi`
pub const M_4PI_F: f32 = 12.566_370_614_359_172;
/// `pi/4`
pub const M_PI_4F: f32 = core::f32::consts::FRAC_PI_4;
/// `sqrt(2)`
pub const M_SQRT2_F: f32 = core::f32::consts::SQRT_2;
/// `cbrt(2)`
pub const M_CBRT2_F: f32 = 1.259_921_049_894_873_2;
/// `sqrt(1/2)`
pub const M_SQRT1_2F: f32 = core::f32::consts::FRAC_1_SQRT_2;
/// `sqrt(3)`
pub const M_SQRT3_F: f32 = 1.732_050_807_568_877_2;
/// `ln(2)`
pub const M_LN2_F: f32 = core::f32::consts::LN_2;
/// `ln(10)`
pub const M_LN10_F: f32 = core::f32::consts::LN_10;

/* The C library's names, so that ported formulas read like the original. */

macro_rules! libm1 {
    ($($c:ident $r:ident;)+) => {$(
        #[inline(always)]
        pub fn $c(x: f32) -> f32 {
            x.$r()
        }
    )+};
}

libm1! {
    sqrtf sqrt;
    fabsf abs;
    floorf floor;
    ceilf ceil;
    truncf trunc;
    roundf round;
    sinf sin;
    cosf cos;
    tanf tan;
    asinf asin;
    acosf acos;
    atanf atan;
    sinhf sinh;
    coshf cosh;
    tanhf tanh;
    expf exp;
    exp2f exp2;
    expm1f exp_m1;
    logf ln;
    log2f log2;
    log10f log10;
    log1pf ln_1p;
    cbrtf cbrt;
}

#[inline(always)]
pub fn atan2f(y: f32, x: f32) -> f32 {
    y.atan2(x)
}

#[inline(always)]
pub fn powf(x: f32, y: f32) -> f32 {
    x.powf(y)
}

#[inline(always)]
pub fn hypotf(x: f32, y: f32) -> f32 {
    x.hypot(y)
}

#[inline(always)]
pub fn fmodf(x: f32, y: f32) -> f32 {
    /* Nothing to do, as nearly always: `%` is a function of the library, and noise asks for each of its octaves. */
    if x.abs() < y.abs() { x } else { x % y }
}

#[inline(always)]
pub fn copysignf(x: f32, y: f32) -> f32 {
    x.copysign(y)
}

/// The larger one; if one is NaN, the other. Not the same as `max`. Written out, because `f32::max` leaves open which
/// zero comes out for 0 and -0; like the library of the original this gives the second.
#[inline(always)]
pub fn fmaxf(a: f32, b: f32) -> f32 {
    if a > b || b.is_nan() { a } else { b }
}

/// The smaller one; if one is NaN, the other. Not the same as `min`.
#[inline(always)]
pub fn fminf(a: f32, b: f32) -> f32 {
    if a < b || b.is_nan() { a } else { b }
}

/// `x * 2^exp`, rounded once.
#[inline(always)]
pub fn ldexpf(x: f32, exp: i32) -> f32 {
    /* Every float times 2^exp fits a double for these exponents; beyond them the result is 0 or infinite anyway. */
    let e = exp.clamp(-400, 400);
    (x as f64 * f64::from_bits(((1023 + e) as u64) << 52)) as f32
}

#[inline(always)]
pub fn abs(x: i32) -> i32 {
    if x > 0 { x } else { x.wrapping_neg() }
}

macro_rules! impl_min_max {
    ($($t:ty)+) => {$(
        impl MinMax for $t {
            #[inline(always)]
            fn op_min(self, b: Self) -> Self {
                if self < b { self } else { b }
            }
            #[inline(always)]
            fn op_max(self, b: Self) -> Self {
                if self > b { self } else { b }
            }
        }
    )+};
}
impl_min_max!(i32 u32 u64 usize f32 f64);

impl MakeZero for f32 {
    #[inline(always)]
    fn make_zero() -> f32 {
        0.0
    }
}

/* Int/Float conversion */

/// `as_int(uint)`
#[inline(always)]
pub const fn as_int(i: u32) -> i32 {
    i as i32
}

/// `as_uint(int)`
#[inline(always)]
pub const fn as_uint(i: i32) -> u32 {
    i as u32
}

/// `as_uint(float)`: the bits of the float.
#[inline(always)]
pub const fn as_uint_f(f: f32) -> u32 {
    f.to_bits()
}

#[inline(always)]
pub const fn __float_as_int(f: f32) -> i32 {
    f.to_bits() as i32
}

#[inline(always)]
pub const fn __int_as_float(i: i32) -> f32 {
    f32::from_bits(i as u32)
}

#[inline(always)]
pub const fn __float_as_uint(f: f32) -> u32 {
    f.to_bits()
}

#[inline(always)]
pub const fn __uint_as_float(i: u32) -> f32 {
    f32::from_bits(i)
}

/// `(int)f` as the processor does it: cuts off the fraction; NaN and what does not fit become `i32::MIN`.
/// Rust's `as i32` differs there (NaN gives 0, the rest the nearest limit).
///
/// `unsafe`, because every texture, table and random number needs this, and one instruction does what takes seven without it.
#[inline(always)]
pub fn float_to_int(f: f32) -> i32 {
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::{_mm_cvttss_si32, _mm_set_ss};
        /* SAFETY: needs SSE only, which every x86-64 processor has, and touches no memory. */
        unsafe { _mm_cvttss_si32(_mm_set_ss(f)) }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        float_to_int_plain(f)
    }
}

/// `float_to_int` for other processors. The test compares them.
#[cfg(any(test, not(target_arch = "x86_64")))]
#[inline(always)]
fn float_to_int_plain(f: f32) -> i32 {
    if f < 2147483648.0 { f as i32 } else { i32::MIN }
}

/// `(uint)f` as the original's code does it on this processor: through a 64 bit integer.
#[inline(always)]
pub fn float_to_uint(f: f32) -> u32 {
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::{_mm_cvttss_si64, _mm_set_ss};
        /* SAFETY: needs SSE only, which every x86-64 processor has, and touches no memory. */
        unsafe { _mm_cvttss_si64(_mm_set_ss(f)) as u32 }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        float_to_uint_plain(f)
    }
}

/// `float_to_uint` for other processors.
#[cfg(any(test, not(target_arch = "x86_64")))]
#[inline(always)]
fn float_to_uint_plain(f: f32) -> u32 {
    if f < 9.223372036854775808e18 { f as i64 as u32 } else { 0 }
}

/// `_mm_cvtps_epi32` on one lane: rounds to the nearest whole number, even on ties; NaN and what does not fit become
/// `i32::MIN`.
#[inline(always)]
pub fn float_to_int_nearest(f: f32) -> i32 {
    float_to_int(f.round_ties_even())
}

#[inline(always)]
pub const fn uint16_pack_to_uint(a: u32, b: u32) -> u32 {
    (a << 16) | b
}

#[inline(always)]
pub const fn uint16_unpack_from_uint_0(i: u32) -> u32 {
    i >> 16
}

#[inline(always)]
pub const fn uint16_unpack_from_uint_1(i: u32) -> u32 {
    i & 0xFFFF
}

/* Versions of functions which are safe for fast math. */

#[inline(always)]
pub fn isnan_safe(f: f32) -> bool {
    let x = __float_as_uint(f);
    (x << 1) > 0xff000000
}

impl IsfiniteSafe for f32 {
    #[inline(always)]
    fn isfinite_safe(self) -> bool {
        /* By IEEE 754 rule, 2*Inf equals Inf. The original's roundabout test comes down to this. */
        self.is_finite()
    }
}

impl EnsureFinite for f32 {
    type Output = f32;
    #[inline(always)]
    fn ensure_finite(self) -> f32 {
        if self.is_finite() { self } else { 0.0 }
    }
}

#[inline(always)]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if x < edge0 {
        0.0
    } else if x >= edge1 {
        1.0
    } else {
        let t = (x - edge0) / (edge1 - edge0);
        (3.0 - 2.0 * t) * (t * t)
    }
}

#[inline(always)]
pub fn saturatef(a: f32) -> f32 {
    clamp(a, 0.0, 1.0)
}

#[inline(always)]
pub fn floor_to_int(f: f32) -> i32 {
    float_to_int(floorf(f))
}

/// `floorfrac(float, int *)`
#[inline(always)]
pub fn floorfrac(x: f32, i: &mut i32) -> f32 {
    let f = floorf(x);
    *i = float_to_int(f);
    x - f
}

#[inline(always)]
pub fn ceil_to_int(f: f32) -> i32 {
    float_to_int(ceilf(f))
}

#[inline(always)]
pub fn fractf(x: f32) -> f32 {
    x - floorf(x)
}

/// Adapted from `godot-engine` math_funcs.h.
#[inline(always)]
pub fn wrapf(value: f32, max: f32, min: f32) -> f32 {
    let range = max - min;
    if range != 0.0 { value - (range * floorf((value - min) / range)) } else { min }
}

#[inline(always)]
pub fn pingpongf(a: f32, b: f32) -> f32 {
    if b != 0.0 { fabsf(fractf((a - b) / (b * 2.0)) * b * 2.0 - b) } else { 0.0 }
}

#[inline(always)]
pub fn smoothminf(a: f32, b: f32, k: f32) -> f32 {
    if k != 0.0 {
        let h = fmaxf(k - fabsf(a - b), 0.0) / k;
        return fminf(a, b) - h * h * h * k * (1.0 / 6.0);
    }
    fminf(a, b)
}

#[inline(always)]
pub fn signf(f: f32) -> f32 {
    if f < 0.0 { -1.0 } else { 1.0 }
}

#[inline(always)]
pub fn nonzerof(f: f32, eps: f32) -> f32 {
    if fabsf(f) < eps {
        return signf(f) * eps;
    }
    f
}

/// The behavior of `atan2(0, 0)` is undefined on many platforms, to ensure consistent behavior, we
/// return 0 in this case. See !126951.
/// Computes the angle between the positive x axis and the vector pointing from origin to (x, y).
#[inline(always)]
pub fn compatible_atan2(y: f32, x: f32) -> f32 {
    if x == 0.0 && y == 0.0 { 0.0 } else { atan2f(y, x) }
}

/// `signum` function testing for zero. Matches GLSL and OSL functions.
#[inline(always)]
pub fn compatible_signf(f: f32) -> f32 {
    if f == 0.0 {
        return 0.0;
    }
    signf(f)
}

#[inline(always)]
pub fn smoothstepf(f: f32) -> f32 {
    if f <= 0.0 {
        return 0.0;
    }
    if f >= 1.0 {
        return 1.0;
    }
    let ff = f * f;
    3.0 * ff - 2.0 * ff * f
}

/// `mod(int, int)`; `mod` is a word of the language in Rust.
#[inline(always)]
pub fn mod_int(x: i32, m: i32) -> i32 {
    (x % m + m) % m
}

#[inline(always)]
pub fn inverse_lerp(a: f32, b: f32, x: f32) -> f32 {
    (x - a) / (b - a)
}

/// Cubic interpolation between b and c, a and d are the previous and next point.
#[inline(always)]
pub fn cubic_interp(a: f32, b: f32, c: f32, d: f32, x: f32) -> f32 {
    0.5 * (((d + 3.0 * (b - c) - a) * x + (2.0 * a - 5.0 * b + 4.0 * c - d)) * x + (c - a)) * x + b
}

/* NaN-safe math ops */

#[inline(always)]
pub fn safe_sqrtf(f: f32) -> f32 {
    sqrtf(max(f, 0.0))
}

#[inline(always)]
pub fn inversesqrtf(f: f32) -> f32 {
    if f > 0.0 { 1.0 / sqrtf(f) } else { 0.0 }
}

#[inline]
pub fn safe_asinf(a: f32) -> f32 {
    asinf(clamp(a, -1.0, 1.0))
}

#[inline]
pub fn safe_acosf(a: f32) -> f32 {
    acosf(clamp(a, -1.0, 1.0))
}

#[inline]
pub fn compatible_powf(x: f32, y: f32) -> f32 {
    if y == 0.0 {
        /* x^0 -> 1, including 0^0. */
        return 1.0;
    }
    if x == 0.0 {
        return 0.0;
    }
    powf(x, y)
}

#[inline]
pub fn safe_powf(a: f32, b: f32) -> f32 {
    if a < 0.0 && b != float_to_int(b) as f32 {
        return 0.0;
    }
    compatible_powf(a, b)
}

/// `safe_divide(float, float)`
impl crate::overload::SafeDivide for f32 {
    type Output = f32;
    #[inline(always)]
    fn safe_divide(self, b: f32) -> f32 {
        if b != 0.0 { self / b } else { 0.0 }
    }
}

#[inline]
pub fn safe_logf(a: f32, b: f32) -> f32 {
    if a <= 0.0 || b <= 0.0 {
        return 0.0;
    }
    crate::overload::safe_divide(logf(a), logf(b))
}

#[inline]
pub fn safe_modulo(a: f32, b: f32) -> f32 {
    if b != 0.0 { fmodf(a, b) } else { 0.0 }
}

#[inline]
pub fn safe_floored_modulo(a: f32, b: f32) -> f32 {
    if b != 0.0 { a - floorf(a / b) * b } else { 0.0 }
}

#[inline(always)]
pub fn sin_from_cos(c: f32) -> f32 {
    safe_sqrtf(1.0 - sqr(c))
}

#[inline(always)]
pub fn cos_from_sin(s: f32) -> f32 {
    safe_sqrtf(1.0 - sqr(s))
}

#[inline(always)]
pub fn sin_sqr_to_one_minus_cos(s_sq: f32) -> f32 {
    /* Using second-order Taylor expansion at small angles for better accuracy. */
    if s_sq > 0.0004 { 1.0 - safe_sqrtf(1.0 - s_sq) } else { 0.5 * s_sq }
}

#[inline(always)]
pub fn one_minus_cos(angle: f32) -> f32 {
    /* Using second-order Taylor expansion at small angles for better accuracy. */
    if angle > 0.02 { 1.0 - cosf(angle) } else { 0.5 * sqr(angle) }
}

/// 2^a.
#[inline(always)]
pub const fn power_of_2(a: i32) -> i32 {
    1i32.wrapping_shl(a as u32)
}

#[inline(always)]
pub fn pow20(a: f32) -> f32 {
    sqr(sqr(sqr(sqr(a)) * a))
}

#[inline(always)]
pub fn pow22(a: f32) -> f32 {
    sqr(a * sqr(sqr(sqr(a)) * a))
}

/* `beta()` is left out: nothing in the original calls it. */

#[inline(always)]
pub const fn xor_mask(x: f32, y: u32) -> f32 {
    __uint_as_float(__float_as_uint(x) ^ y)
}

#[inline(always)]
pub const fn or_mask(x: f32, y: u32) -> f32 {
    __uint_as_float(__float_as_uint(x) | y)
}

#[inline]
pub fn bits_to_01(bits: u32) -> f32 {
    bits as f32 * (1.0 / 0xFFFFFFFFu32 as f32)
}

impl IsZero for f32 {
    #[inline(always)]
    fn is_zero(self) -> bool {
        self == 0.0
    }
}

/// `popcount(uint)`
#[inline(always)]
pub const fn popcount(x: u32) -> u32 {
    x.count_ones()
}

/// `popcount(uint64_t)`
#[inline(always)]
pub const fn popcount_u64(x: u64) -> u32 {
    x.count_ones()
}

/// x must not be 0.
#[inline(always)]
pub const fn count_leading_zeros(x: u32) -> u32 {
    debug_assert!(x != 0);
    x.leading_zeros()
}

/// x must not be 0.
#[inline(always)]
pub const fn count_trailing_zeros(x: u32) -> u32 {
    debug_assert!(x != 0);
    x.trailing_zeros()
}

/// Place of the lowest set bit counted from 1, or 0 if there is none.
#[inline(always)]
pub const fn find_first_set(x: u32) -> u32 {
    if x != 0 { x.trailing_zeros() + 1 } else { 0 }
}

/// Returns true if their absolute difference is smaller than abs_diff (for numbers near zero)
/// or their relative difference is less than ulp_diff ULPs.
#[inline(always)]
pub fn compare_floats(a: f32, b: f32, abs_diff: f32, ulp_diff: i32) -> bool {
    if fabsf(a - b) < abs_diff {
        return true;
    }
    if (a < 0.0) != (b < 0.0) {
        return false;
    }
    abs(__float_as_int(a).wrapping_sub(__float_as_int(b))) < ulp_diff
}

/// Return value which is greater than the given one and is a power of two.
#[inline(always)]
pub const fn next_power_of_two(x: u32) -> u32 {
    if x == 0 { 1 } else { 1u32.wrapping_shl(32 - count_leading_zeros(x)) }
}

/// Return value which is lower than the given one and is a power of two.
#[inline(always)]
pub const fn prev_power_of_two(x: u32) -> u32 {
    if x < 2 { x } else { 1 << (31 - count_leading_zeros(x - 1)) }
}

/// Reverses the bits of a 32 bit integer.
#[inline(always)]
pub const fn reverse_integer_bits(x: u32) -> u32 {
    x.reverse_bits()
}

/// Solve quadratic equation a*x^2 + b*x + c = 0, adapted from Mitsuba 3
/// The solution is ordered so that x1 <= x2.
/// Returns true if at least one solution is found.
#[inline(always)]
pub fn solve_quadratic(a: f32, b: f32, c: f32, x1: &mut f32, x2: &mut f32) -> bool {
    /* If the equation is linear, the solution is -c/b, but b has to be non-zero. */
    let valid_linear = (a == 0.0) && (b != 0.0);
    *x2 = -c / b;
    *x1 = *x2;

    let discriminant = sqr(b) - 4.0 * a * c;
    /* Allow slightly negative discriminant in case of numerical precision issues. */
    let valid_quadratic = (a != 0.0) && (discriminant > -1e-5);

    if valid_quadratic {
        /* Numerically stable version of (-b ± sqrt(discriminant)) / (2 * a), avoiding catastrophic
         * cancellation when `b` is very close to `sqrt(discriminant)`, by finding the solution of
         * greater magnitude which does not suffer from loss of precision, then using the identity
         * x1 * x2 = c / a. */
        let temp = -0.5 * (b + copysignf(safe_sqrtf(discriminant), b));
        let r1 = temp / a;
        let r2 = c / temp;

        *x1 = fminf(r1, r2);
        *x2 = fmaxf(r1, r2);
    }

    valid_linear || valid_quadratic
}

/// Defines a closed interval [min, max].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Interval<T> {
    pub min: T,
    pub max: T,
}

impl<T: Copy + PartialOrd + core::ops::Sub<Output = T>> Interval<T> {
    #[inline(always)]
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    pub fn is_empty(&self) -> bool {
        /* NaN-safe comparison. */
        !(self.min < self.max)
    }

    #[inline(always)]
    pub fn contains(&self, value: T) -> bool {
        value >= self.min && value <= self.max
    }

    #[inline(always)]
    pub fn length(&self) -> T {
        self.max - self.min
    }
}

impl<T: core::ops::DivAssign<S>, S: Copy> core::ops::DivAssign<S> for Interval<T> {
    #[inline(always)]
    fn div_assign(&mut self, f: S) {
        self.min /= f;
        self.max /= f;
    }
}

/// Computes the intersection of two intervals.
#[inline(always)]
pub fn intervals_intersection<T: MinMax>(first: &Interval<T>, second: &Interval<T>) -> Interval<T> {
    Interval { min: max(first.min, second.min), max: min(first.max, second.max) }
}

/// Defines the minimal and maximal values of a quantity.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Extrema<T> {
    pub min: T,
    pub max: T,
}

impl<T: Copy> Extrema<T> {
    /// `Extrema(value)`
    #[inline(always)]
    pub fn from_value(value: T) -> Self {
        Extrema { min: value, max: value }
    }

    /// `Extrema(min, max)`
    #[inline(always)]
    pub fn new(min: T, max: T) -> Self {
        Extrema { min, max }
    }

    #[inline(always)]
    pub fn range(&self) -> T
    where
        T: core::ops::Sub<Output = T>,
    {
        self.max - self.min
    }
}

impl<T: Copy + core::ops::Mul<Output = T>> core::ops::Mul<T> for Extrema<T> {
    type Output = Self;
    #[inline(always)]
    fn mul(self, b: T) -> Self {
        Extrema { min: self.min * b, max: self.max * b }
    }
}

impl<T: core::ops::Add<Output = T>> core::ops::Add for Extrema<T> {
    type Output = Self;
    #[inline(always)]
    fn add(self, b: Self) -> Self {
        Extrema { min: self.min + b.min, max: self.max + b.max }
    }
}

impl<T: Copy + core::ops::Add<Output = T>> core::ops::AddAssign for Extrema<T> {
    #[inline(always)]
    fn add_assign(&mut self, b: Self) {
        *self = *self + b;
    }
}

/// Returns the extrema of both extrema.
#[inline(always)]
pub fn merge_extrema<T: MinMax>(a: &Extrema<T>, b: &Extrema<T>) -> Extrema<T> {
    Extrema { min: min(a.min, b.min), max: max(a.max, b.max) }
}

/// `merge(Extrema, T)`
#[inline(always)]
pub fn merge_extrema_value<T: MinMax>(a: &Extrema<T>, v: T) -> Extrema<T> {
    Extrema { min: min(a.min, v), max: max(a.max, v) }
}

#[inline(always)]
pub fn float_to_byte(val: f32) -> u8 {
    /* Use rounding semantic to reduce the average roundtrip error of
     * byte_to_float(float_to_byte(x)). */
    if val <= 0.0 {
        0
    } else if val > (1.0 - 0.5 / 255.0) {
        255
    } else {
        float_to_int((255.0 * val) + 0.5) as u8
    }
}

#[inline(always)]
pub fn byte_to_float(val: u8) -> f32 {
    val as f32 * (1.0 / 255.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compare(step: usize) {
        for bits in (0..=u32::MAX).step_by(step).chain([0.0f32, 2147483648.0, 9.223372036854775808e18].map(f32::to_bits)) {
            for bits in [bits.wrapping_sub(1), bits, bits ^ 0x8000_0000] {
                let f = f32::from_bits(bits);
                assert_eq!(float_to_int(f), float_to_int_plain(f), "(int){f:e}, bits {bits:#x}");
                assert_eq!(float_to_uint(f), float_to_uint_plain(f), "(uint){f:e}, bits {bits:#x}");
            }
        }
    }

    #[test]
    fn whole_numbers_are_the_same_in_both_versions() {
        compare(4099);
    }

    #[test]
    #[ignore = "all 4294967296 floats: a minute or more"]
    fn whole_numbers_of_all_floats() {
        compare(1);
    }
}
