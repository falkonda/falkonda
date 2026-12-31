//! What the processor does with numbers that have a point, where it isn't what every language does.

use super::ops::Kind;

/// To a whole number, after it was made 2 to the power of `by` as large.
pub fn whole(kind: Kind, value: f32, by: i32) -> u32 {
    let value = f64::from(value) * f64::from(1u32 << (by & 15));
    let value = match kind {
        Kind::FRound => value.round_ties_even(),
        Kind::FFloor => value.floor(),
        Kind::FCeil => value.ceil(),
        _ => value.trunc(),
    };
    if kind == Kind::FTruncU {
        return if value.is_nan() {
            !0
        } else if value < 0.0 {
            value.max(-2_147_483_648.0) as i32 as u32
        } else {
            value as u32
        };
    }
    if value.is_nan() { 0x7FFF_FFFF } else { value as i32 as u32 }
}

pub fn constant(number: i32) -> u32 {
    let value: f32 = match number {
        0 => 0.0,
        1 => 1.0,
        2 => 2.0,
        3 => 0.5,
        _ => 0.0,
    };
    value.to_bits()
}

/// A step of a division or a root, which the processor does in many of them. The one that finds out by how much the
/// result has to be shifted (`FMkdadj`, `FMksadj`) already gives the whole result here, right to the last bit, and the
/// last ones hand it over. What comes between are the real steps, as programs use them for less exact results too.
pub fn step(kind: Kind, old: u32, one: u32, two: u32) -> u32 {
    let (was, a, b) = (f32::from_bits(old), f32::from_bits(one), f32::from_bits(two));
    let value = match kind {
        Kind::FMulAddN => return sum(Kind::FMulAdd, was, a, b).to_bits(),
        Kind::FDivN => return old,
        Kind::FAddExpM => return one,
        Kind::FMkdadj => a / was,
        Kind::FMksadj => a.sqrt(),
        Kind::FRecip0 => 1.0 / a,
        Kind::FRsqrt0 => 1.0 / a.sqrt(),
        Kind::FDiv0 => 1.0 / near(a),
        Kind::FSqrt0 => 1.0 / near(a).abs().sqrt(),
        Kind::FNexp => -near(a),
        // As much larger as the other one is than 1.
        _ => was * f32::from_bits(one & 0xFF80_0000),
    };
    if value.is_nan() && !was.is_nan() && !a.is_nan() { 0x7FC0_0000 } else { value.to_bits() }
}

/// The same number times 4, 16 and so on, so that it is from 1 up to 4.
fn near(value: f32) -> f32 {
    if !value.is_normal() {
        return 1f32.copysign(value);
    }
    let bits = value.to_bits();
    f32::from_bits(bits & 0x807F_FFFF | (127 + (bits >> 23 & 1 ^ 1)) << 23)
}

/// Sums and products.
pub fn sum(kind: Kind, old: f32, one: f32, two: f32) -> f32 {
    let (value, has_third) = match kind {
        Kind::FAdd => (one + two, false),
        Kind::FSub => (one - two, false),
        Kind::FMul => (one * two, false),
        Kind::FMulAdd => (one.mul_add(two, old), true),
        // No number stays as it is, also in its sign.
        _ => ((if one.is_nan() { one } else { -one }).mul_add(two, old), true),
    };
    let was = one.is_nan() || two.is_nan() || has_third && old.is_nan();
    // What is no number since now has no sign, whatever the processor under us makes of it.
    if value.is_nan() && !was { f32::from_bits(0x7FC0_0000) } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the usual library divides, instruction by instruction.
    fn divide(a: f32, b: f32) -> f32 {
        let (one, two) = (a.to_bits(), b.to_bits());
        let maddn = |old: &mut u32, x: u32, y: u32| *old = step(Kind::FMulAddN, *old, x, y);
        let neg = |x: u32| x ^ 1 << 31;
        let f3 = step(Kind::FDiv0, 0, two, 0);
        let f4 = step(Kind::FNexp, 0, two, 0);
        let mut f5 = constant(1);
        maddn(&mut f5, f4, f3);
        let (mut f6, mut f7) = (f3, two);
        let mut f2 = step(Kind::FNexp, 0, one, 0);
        let own = f6;
        maddn(&mut f6, f5, own);
        let (mut f5, mut f0, mut f8) = (constant(1), 0, neg(f2));
        maddn(&mut f5, f4, f6);
        maddn(&mut f0, f8, f3);
        f7 = step(Kind::FMkdadj, f7, one, 0);
        let own = f6;
        maddn(&mut f6, f5, own);
        maddn(&mut f8, f4, f0);
        maddn(&mut f0, f8, f6);
        f2 = neg(f2);
        maddn(&mut f2, f4, f0);
        // The quotient of what is left is nearly right by itself already.
        if a.is_normal() && b.is_normal() {
            let quotient = f32::from_bits(f0);
            assert!((quotient / (near(a) / near(b)) - 1.0).abs() < 1e-6, "{a} / {b}");
        }
        f0 = step(Kind::FAddExpM, f0, f7, 0);
        f6 = step(Kind::FAddExp, f6, f7, 0);
        f32::from_bits(step(Kind::FDivN, f0, f2, f6))
    }

    #[test]
    fn divisions_are_right_to_the_last_bit() {
        let some = [0.0, -0.0, 1.0, -3.0, 1e-40, 3e38, f32::INFINITY, 7.5, 1e-20, -65536.0, 0.1];
        for a in some {
            for b in some {
                assert_eq!(divide(a, b).to_bits(), sum(Kind::FAdd, 0.0, a / b, -0.0).to_bits() & if (a / b).is_nan() { !(1 << 31) } else { !0 }, "{a} / {b}");
            }
        }
        assert_eq!(near(0.3), 1.2);
        assert_eq!(near(-20.0), -1.25);
        assert_eq!(near(8.0), 2.0);
    }
}
