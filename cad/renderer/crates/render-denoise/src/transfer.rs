//! From brightness to the numbers of the network and back. The network was taught with numbers between 0 and 1 in which steps
//! look equally large to the eye: for albedo the sRGB curve, for pictures with any brightness a curve of three parts, a line for the darkest,
//! a power and a logarithm for the brightest (constants of the library, single bits matter).

use crate::lanes::Lanes;

const A: f32 = f32::from_bits(0x44b0_9ace); // 1412.83765
const B: f32 = f32::from_bits(0x3fd2_ade4); // 1.64593172
const C: f32 = f32::from_bits(0x3edc_de7e); // 0.431384981
const D: f32 = f32::from_bits(0xbb40_c470); // -0.00294139609
const E: f32 = f32::from_bits(0x3e45_46e5); // 0.192653254
const F: f32 = f32::from_bits(0x3bcd_22e0); // 0.00626026094
const G: f32 = f32::from_bits(0x3f7f_a592); // 0.998620152
/// Up to here the line, then the power, the first as brightness, the second as the curve's value.
const LINE_END: (f32, f32) = (f32::from_bits(0x35d3_fdc0), f32::from_bits(0x3b12_3ea5));
/// Up to here the power, then the logarithm.
const POWER_END: (f32, f32) = (f32::from_bits(0x3d03_ed56), f32::from_bits(0x3ebd_f067));
/// 1 / C as the library has it.
const C_INVERSE: f32 = f32::from_bits(0x4014_5bff); // 2.318115
/// The curve's value of the brightest number, 65504; the network sees the curve divided by this.
pub const CURVE_MAX: f32 = f32::from_bits(0x4048_a5ca); // 3.13511896

/// The library's natural logarithm: a polynomial after taking the exponent off.
#[inline(always)]
pub fn log<L: Lanes>(l: L, x: L::V) -> L::V {
    let (zero, one) = (l.splat(0.0), l.splat(1.0));
    let not_positive = l.less_equal(x, zero);
    let negative = l.less(x, zero);
    let (fraction, exponent) = l.fraction_exponent(l.select(not_positive, one, x));
    let y = l.sub(one, fraction);
    let mut p = l.splat(f32::from_bits(0x3fdf_e28e));
    for bits in [
        0xc01f_5af7, 0x3ffe_0193, 0xbf19_8181, 0x3eaf_548d, 0x3e33_a0af, 0x3e80_fb87, 0x3eaa_a11c, 0x3f00_0010, 0x3f80_0000,
    ] {
        p = l.mul_add(y, p, l.splat(f32::from_bits(bits)));
    }
    let result = l.mul_sub(exponent, l.splat(f32::from_bits(0x3f31_7218)), l.mul(y, p));
    let special = l.select(negative, l.splat(f32::NAN), l.splat(f32::NEG_INFINITY));
    l.select(not_positive, special, result)
}

/// The library's `exp(x) * b + c`: the last multiplication of the exponential is where `b` and `c` go in.
#[inline(always)]
fn exp_with<L: Lanes>(l: L, x: L::V, last: impl Fn(L::V, L::V) -> L::V, zero: L::V) -> L::V {
    let k = l.floor(l.mul(x, l.splat(f32::from_bits(0x3fb8_aa3b))));
    let r = l.mul_add(k, l.splat(f32::from_bits(0xbf31_7200)), x);
    let r = l.mul_add(k, l.splat(f32::from_bits(0xb5bf_be8e)), r);
    let mut p = l.splat(f32::from_bits(0x3990_7835));
    for bits in [0x3aaa_f7b5, 0x3c09_475d, 0x3d2a_9d49, 0x3e2a_ab20, 0x3eff_fffd, 0x3f80_0000, 0x3f80_0000] {
        p = l.mul_add(p, r, l.splat(f32::from_bits(bits)));
    }
    let result = last(p, l.power_of_two(k));
    let result = l.select(l.less(l.splat(127.0), k), l.splat(f32::INFINITY), result);
    l.select(l.less_equal(k, l.splat(-127.0)), zero, result)
}

/// Brightness to the number that the network sees, 0 to 1.
#[inline(always)]
pub fn forward<L: Lanes>(l: L, x: L::V) -> L::V {
    let line = l.mul(x, l.splat(A));
    let power = {
        let e = l.mul(log(l, x), l.splat(C));
        let last = |p, scale| l.mul_add(l.mul(p, scale), l.splat(B), l.splat(D));
        exp_with(l, e, last, l.splat(D))
    };
    let logarithm = l.mul_add(log(l, l.add(x, l.splat(F))), l.splat(E), l.splat(G));
    let curve = l.select(l.less_equal(x, l.splat(POWER_END.0)), power, logarithm);
    let curve = l.select(l.less_equal(x, l.splat(LINE_END.0)), line, curve);
    l.mul(curve, l.splat(1.0 / CURVE_MAX))
}

/// The number of the network back to brightness.
#[inline(always)]
pub fn inverse<L: Lanes>(l: L, y: L::V) -> L::V {
    let y = l.mul(y, l.splat(CURVE_MAX));
    let line = l.div(y, l.splat(A));
    let power = {
        let base = l.div(l.add(y, l.splat(-D)), l.splat(B));
        exp_with(l, l.mul(log(l, base), l.splat(C_INVERSE)), |p, scale| l.mul(p, scale), l.splat(0.0))
    };
    let logarithm = {
        let e = l.div(l.add(y, l.splat(-G)), l.splat(E));
        exp_with(l, e, |p, scale| l.mul_add(p, scale, l.splat(-F)), l.splat(-F))
    };
    let curve = l.select(l.less_equal(y, l.splat(POWER_END.1)), power, logarithm);
    l.select(l.less_equal(y, l.splat(LINE_END.1)), line, curve)
}

/// Up to here the sRGB curve is a line: as brightness, and as the curve's value.
const SRGB_LINE_END: (f32, f32) = (0.0031308, 0.04045);

/// A colour from 0 to 1 to its place on the sRGB curve: how the network sees albedo that is cleaned alone.
#[inline(always)]
pub fn srgb_forward<L: Lanes>(l: L, x: L::V) -> L::V {
    let line = l.mul(x, l.splat(12.92));
    let power = {
        let e = l.mul(log(l, x), l.splat(1.0 / 2.4));
        let last = |p, scale| l.mul_add(l.mul(p, scale), l.splat(1.055), l.splat(-0.055));
        exp_with(l, e, last, l.splat(-0.055))
    };
    l.select(l.less_equal(x, l.splat(SRGB_LINE_END.0)), line, power)
}

/// From the sRGB curve back to brightness.
#[inline(always)]
pub fn srgb_inverse<L: Lanes>(l: L, y: L::V) -> L::V {
    let line = l.div(y, l.splat(12.92));
    let power = {
        let base = l.div(l.add(y, l.splat(0.055)), l.splat(1.055));
        exp_with(l, l.mul(log(l, base), l.splat(2.4)), |p, scale| l.mul(p, scale), l.splat(0.0))
    };
    l.select(l.less_equal(y, l.splat(SRGB_LINE_END.1)), line, power)
}
