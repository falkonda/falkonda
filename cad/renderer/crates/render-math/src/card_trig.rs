/* SPDX-License-Identifier: Apache-2.0 */

//! Sines and the like for the graphics card, in single precision only: `libm` computes them with doubles, for which these
//! cards have few units. A few last bits off, see the test.

#[cfg(target_arch = "nvptx64")]
use core::f32::math::{mul_add, round_ties_even, sqrt};
#[cfg(not(target_arch = "nvptx64"))]
use tests::{mul_add, round_ties_even, sqrt};

/// `x` minus the nearest multiple of pi/2, and which one that is, modulo 4.
#[inline(always)]
fn reduce(x: f32) -> (f32, u32) {
    let n = round_ties_even(x * core::f32::consts::FRAC_2_PI);
    /* pi/2 in three parts (Cody and Waite). Good up to some 10^5, and nobody here goes further. */
    let r = mul_add(n, -core::f32::consts::FRAC_PI_2, x);
    let r = mul_add(n, 4.371_138_8e-8, r);
    let r = mul_add(n, 1.715_124_5e-15, r);
    (r, n as i32 as u32)
}

/* Polynomials of the Cephes library, for -pi/4 to pi/4. */
#[inline(always)]
fn sin_part(r: f32) -> f32 {
    let z = r * r;
    let p = mul_add(mul_add(-1.951_529_589_1e-4, z, 8.332_160_873_6e-3), z, -1.666_665_461_1e-1);
    mul_add(p * z, r, r)
}
#[inline(always)]
fn cos_part(r: f32) -> f32 {
    let z = r * r;
    let p = mul_add(mul_add(2.443_315_711_8e-5, z, -1.388_731_625_5e-3), z, 4.166_664_568_3e-2);
    mul_add(mul_add(p, z, -0.5), z, 1.0)
}

#[inline(never)]
pub fn sin_cos(x: f32) -> (f32, f32) {
    let (r, n) = reduce(x);
    let (s, c) = (sin_part(r), cos_part(r));
    let (s, c) = if n & 1 == 0 { (s, c) } else { (c, s) };
    (if n & 2 == 0 { s } else { -s }, if (n + 1) & 2 == 0 { c } else { -c })
}

#[inline(never)]
pub fn sin(x: f32) -> f32 {
    sin_cos(x).0
}

#[inline(never)]
pub fn cos(x: f32) -> f32 {
    sin_cos(x).1
}

#[inline(never)]
pub fn tan(x: f32) -> f32 {
    let (s, c) = sin_cos(x);
    s / c
}

/// As in FreeBSD's `e_asinf.c`, with a root in single precision.
#[inline(never)]
pub fn asin(x: f32) -> f32 {
    let a = x.abs();
    let near = a < 0.5;
    let z = if near { x * x } else { (1.0 - a) * 0.5 };
    let r = z * mul_add(mul_add(-8.656_363_003e-3, z, -4.274_342_209_1e-2), z, 1.666_658_669_7e-1) / mul_add(-7.066_296_339e-1, z, 1.0);
    if near {
        return mul_add(x, r, x);
    }
    /* Not a number beyond 1: the root sees to that. */
    let s = sqrt(z);
    let y = core::f32::consts::FRAC_PI_2 - 2.0 * mul_add(s, r, s);
    if x < 0.0 { -y } else { y }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn mul_add(a: f32, b: f32, c: f32) -> f32 {
        a.mul_add(b, c)
    }
    pub fn round_ties_even(x: f32) -> f32 {
        x.round_ties_even()
    }
    pub fn sqrt(x: f32) -> f32 {
        x.sqrt()
    }

    /// Largest error in units of the last place of a number of the size of the result, but at least of `least`.
    fn error(from: f32, to: f32, least: f64, ours: fn(f32) -> f32, exact: fn(f64) -> f64) -> f64 {
        const STEPS: u32 = 400_000;
        (0..=STEPS)
            .map(|i| from + (to - from) * i as f32 / STEPS as f32)
            .map(|x| {
                let exact = exact(f64::from(x));
                let size = exact.abs().max(least) as f32;
                (f64::from(ours(x)) - exact).abs() / f64::from(size.next_up() - size)
            })
            .fold(0.0, f64::max)
    }

    fn within(from: f32, to: f32, least: f64, ours: fn(f32) -> f32, exact: fn(f64) -> f64, most: f64) {
        let error = error(from, to, least, ours, exact);
        assert!(error < most, "{from} to {to}: {error}, and at most {most} is good");
    }

    #[test]
    fn last_bits() {
        within(-10.0, 10.0, 1e-3, sin, f64::sin, 1.6);
        within(-10.0, 10.0, 1e-3, cos, f64::cos, 1.6);
        within(-1e4, 1e4, 0.1, sin, f64::sin, 2.0);
        within(-1e4, 1e4, 0.1, cos, f64::cos, 2.0);
        within(-1.5, 1.5, 1e-3, tan, f64::tan, 4.0);
        within(-1.0, 1.0, 1e-6, asin, f64::asin, 3.0);
        assert_eq!((sin(0.0), cos(0.0), asin(0.0), asin(1.0)), (0.0, 1.0, 0.0, std::f32::consts::FRAC_PI_2));
        assert!(asin(1.1).is_nan() && sin(f32::INFINITY).is_nan() && cos(f32::NAN).is_nan());
        assert_eq!(sin_cos(2.0), (sin(2.0), cos(2.0)));
    }
}
