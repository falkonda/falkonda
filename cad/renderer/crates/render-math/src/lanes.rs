/* SPDX-License-Identifier: Apache-2.0 */

//! Four floats, or four whole numbers, in one register. Not from the original: it makes the two tests that take most of the
//! time of a picture, ray against box (`bvh/nodes.rs`) and ray against triangle (`math_intersect.rs`), do several equal
//! calculations at once, and the noise of `svm/noise.rs`, which the original writes with the same instructions.
//! Written with single floats or `Float4` the compiler spreads them over many small steps.
//!
//! Every operation gives in each lane exactly the bits of the same operation on `f32`; `min(a, b)` is `min` of `overload.rs`
//! (`b` when one is NaN or both are zero), which is what the instruction does.
//!
//! Two versions with the same functions: instructions of x86-64, and arrays for every other processor. The test compares them.

use crate::types_float3::Float3;
use crate::types_float4::Float4;
use crate::types_int4::{Int4, make_int4};

#[cfg(target_arch = "x86_64")]
pub use sse::{F32x4, I32x4};

#[cfg(not(target_arch = "x86_64"))]
pub use plain::{F32x4, I32x4};

/* SAFETY of all blocks: they need SSE2 only, which every x86-64 processor has, and touch no memory. The one that needs more is
 * compiled only for processors that have it. */
#[cfg(target_arch = "x86_64")]
mod sse {
    use core::arch::x86_64::*;

    /// `unsafe`, because tracing rays takes 17 to 32 % fewer instructions with it than without (closest hit; 23 December,
    /// counted with perf in four scenes).
    #[derive(Clone, Copy)]
    pub struct F32x4(__m128);

    #[allow(clippy::should_implement_trait)]
    impl F32x4 {
        #[inline(always)]
        pub fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
            F32x4(unsafe { _mm_setr_ps(x, y, z, w) })
        }
        #[inline(always)]
        pub fn splat(f: f32) -> Self {
            F32x4(unsafe { _mm_set1_ps(f) })
        }
        #[inline(always)]
        pub fn sub(self, b: Self) -> Self {
            F32x4(unsafe { _mm_sub_ps(self.0, b.0) })
        }
        #[inline(always)]
        pub fn add(self, b: Self) -> Self {
            F32x4(unsafe { _mm_add_ps(self.0, b.0) })
        }
        #[inline(always)]
        pub fn mul(self, b: Self) -> Self {
            F32x4(unsafe { _mm_mul_ps(self.0, b.0) })
        }
        #[inline(always)]
        pub fn min(self, b: Self) -> Self {
            F32x4(unsafe { _mm_min_ps(self.0, b.0) })
        }
        #[inline(always)]
        pub fn max(self, b: Self) -> Self {
            F32x4(unsafe { _mm_max_ps(self.0, b.0) })
        }
        /// Bit `i` says whether lane `i` is `>=`.
        #[inline(always)]
        pub fn ge(self, b: Self) -> i32 {
            unsafe { _mm_movemask_ps(_mm_cmpge_ps(self.0, b.0)) }
        }
        /// The upper two lanes, twice.
        #[inline(always)]
        pub fn zwzw(self) -> Self {
            F32x4(unsafe { _mm_movehl_ps(self.0, self.0) })
        }
        /// The first three lanes, turned: the last one comes first. The fourth lane means nothing.
        #[inline(always)]
        pub fn zxy(self) -> Self {
            F32x4(unsafe { _mm_shuffle_ps::<0b01_01_00_10>(self.0, self.0) })
        }
        #[inline(always)]
        pub fn x(self) -> f32 {
            unsafe { _mm_cvtss_f32(self.0) }
        }
        #[inline(always)]
        pub fn y(self) -> f32 {
            unsafe { _mm_cvtss_f32(_mm_shuffle_ps::<0b01_01_01_01>(self.0, self.0)) }
        }
        #[inline(always)]
        pub fn z(self) -> f32 {
            unsafe { _mm_cvtss_f32(_mm_movehl_ps(self.0, self.0)) }
        }
        /// The x of all three, their y, their z. The fourth lanes mean nothing.
        #[inline(always)]
        pub fn transpose([a, b, c]: [Self; 3]) -> [Self; 3] {
            unsafe {
                let xy = _mm_unpacklo_ps(a.0, b.0);
                let zw = _mm_unpackhi_ps(a.0, b.0);
                [
                    F32x4(_mm_movelh_ps(xy, c.0)),
                    F32x4(_mm_shuffle_ps::<0b01_01_11_10>(xy, c.0)),
                    F32x4(_mm_shuffle_ps::<0b10_10_01_00>(zw, c.0)),
                ]
            }
        }
        /// Lanes `I0` and `I1` of this, then `I2` and `I3` of `b`. `MASK` is `lanes(I0, I1, I2, I3)`.
        #[inline(always)]
        pub fn shuffle<const MASK: i32>(self, b: Self) -> Self {
            F32x4(unsafe { _mm_shuffle_ps::<MASK>(self.0, b.0) })
        }
        /// `floorf` of each lane.
        #[inline(always)]
        pub fn floor(self) -> Self {
            #[cfg(target_feature = "sse4.1")]
            {
                F32x4(unsafe { _mm_floor_ps(self.0) })
            }
            #[cfg(not(target_feature = "sse4.1"))]
            {
                let w = self.shuffle::<{ super::lanes(3, 3, 3, 3) }>(self).x();
                F32x4::new(self.x().floor(), self.y().floor(), self.z().floor(), w.floor())
            }
        }
        /// `float_to_int` of each lane.
        #[inline(always)]
        pub fn to_int(self) -> I32x4 {
            I32x4(unsafe { _mm_cvttps_epi32(self.0) })
        }
        /// Turns the bits that are set in `b`.
        #[inline(always)]
        pub fn xor_bits(self, b: I32x4) -> Self {
            F32x4(unsafe { _mm_xor_ps(self.0, _mm_castsi128_ps(b.0)) })
        }
    }

    /// `unsafe`, because the compiler does not find these instructions by itself: it computed the hashes of the noise one lane
    /// after the other (docs/STATUS.md says how much that cost).
    #[derive(Clone, Copy)]
    pub struct I32x4(__m128i);

    #[allow(clippy::should_implement_trait)]
    impl I32x4 {
        #[inline(always)]
        pub fn new(x: i32, y: i32, z: i32, w: i32) -> Self {
            I32x4(unsafe { _mm_setr_epi32(x, y, z, w) })
        }
        #[inline(always)]
        pub fn splat(i: i32) -> Self {
            I32x4(unsafe { _mm_set1_epi32(i) })
        }
        #[inline(always)]
        pub fn to_array(self) -> [i32; 4] {
            unsafe {
                [
                    _mm_cvtsi128_si32(self.0),
                    _mm_cvtsi128_si32(_mm_shuffle_epi32::<0b01>(self.0)),
                    _mm_cvtsi128_si32(_mm_shuffle_epi32::<0b10>(self.0)),
                    _mm_cvtsi128_si32(_mm_shuffle_epi32::<0b11>(self.0)),
                ]
            }
        }
        #[inline(always)]
        pub fn add(self, b: Self) -> Self {
            I32x4(unsafe { _mm_add_epi32(self.0, b.0) })
        }
        #[inline(always)]
        pub fn sub(self, b: Self) -> Self {
            I32x4(unsafe { _mm_sub_epi32(self.0, b.0) })
        }
        #[inline(always)]
        pub fn and(self, b: Self) -> Self {
            I32x4(unsafe { _mm_and_si128(self.0, b.0) })
        }
        #[inline(always)]
        pub fn or(self, b: Self) -> Self {
            I32x4(unsafe { _mm_or_si128(self.0, b.0) })
        }
        #[inline(always)]
        pub fn xor(self, b: Self) -> Self {
            I32x4(unsafe { _mm_xor_si128(self.0, b.0) })
        }
        /// `n` from 0 to 31.
        #[inline(always)]
        pub fn shl(self, n: i32) -> Self {
            I32x4(unsafe { _mm_sll_epi32(self.0, _mm_cvtsi32_si128(n)) })
        }
        /// Shifts zeros in from the left; `n` from 0 to 31.
        #[inline(always)]
        pub fn srl(self, n: i32) -> Self {
            I32x4(unsafe { _mm_srl_epi32(self.0, _mm_cvtsi32_si128(n)) })
        }
        /// All bits of a lane are set where it is less, and none where it is not.
        #[inline(always)]
        pub fn lt(self, b: Self) -> Self {
            I32x4(unsafe { _mm_cmplt_epi32(self.0, b.0) })
        }
        /// All bits of a lane are set where it is equal, and none where it is not.
        #[inline(always)]
        pub fn eq(self, b: Self) -> Self {
            I32x4(unsafe { _mm_cmpeq_epi32(self.0, b.0) })
        }
        /// The bits of `a` that are set here, and those of `b` that are not.
        #[inline(always)]
        pub fn select(self, a: F32x4, b: F32x4) -> F32x4 {
            unsafe {
                let mask = _mm_castsi128_ps(self.0);
                F32x4(_mm_or_ps(_mm_and_ps(mask, a.0), _mm_andnot_ps(mask, b.0)))
            }
        }
        /// Lanes `I0` and `I1` of this, then `I2` and `I3` of `b`. `MASK` is `lanes(I0, I1, I2, I3)`.
        #[inline(always)]
        pub fn shuffle<const MASK: i32>(self, b: Self) -> Self {
            I32x4(unsafe {
                _mm_castps_si128(_mm_shuffle_ps::<MASK>(_mm_castsi128_ps(self.0), _mm_castsi128_ps(b.0)))
            })
        }
    }
}

#[cfg(any(test, not(target_arch = "x86_64")))]
mod plain {
    #[derive(Clone, Copy)]
    pub struct F32x4([f32; 4]);

    #[allow(clippy::should_implement_trait)]
    impl F32x4 {
        #[inline(always)]
        fn each(self, b: Self, f: impl Fn(f32, f32) -> f32) -> Self {
            F32x4(core::array::from_fn(|i| f(self.0[i], b.0[i])))
        }
        #[inline(always)]
        pub fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
            F32x4([x, y, z, w])
        }
        #[inline(always)]
        pub fn splat(f: f32) -> Self {
            F32x4([f; 4])
        }
        #[inline(always)]
        pub fn sub(self, b: Self) -> Self {
            self.each(b, |a, b| a - b)
        }
        #[inline(always)]
        pub fn add(self, b: Self) -> Self {
            self.each(b, |a, b| a + b)
        }
        #[inline(always)]
        pub fn mul(self, b: Self) -> Self {
            self.each(b, |a, b| a * b)
        }
        #[inline(always)]
        pub fn min(self, b: Self) -> Self {
            self.each(b, |a, b| if a < b { a } else { b })
        }
        #[inline(always)]
        pub fn max(self, b: Self) -> Self {
            self.each(b, |a, b| if a > b { a } else { b })
        }
        /// Bit `i` says whether lane `i` is `>=`.
        #[inline(always)]
        pub fn ge(self, b: Self) -> i32 {
            (0..4).map(|i| ((self.0[i] >= b.0[i]) as i32) << i).sum()
        }
        /// The upper two lanes, twice.
        #[inline(always)]
        pub fn zwzw(self) -> Self {
            F32x4([self.0[2], self.0[3], self.0[2], self.0[3]])
        }
        /// The first three lanes, turned: the last one comes first. The fourth lane means nothing.
        #[inline(always)]
        pub fn zxy(self) -> Self {
            F32x4([self.0[2], self.0[0], self.0[1], self.0[1]])
        }
        #[inline(always)]
        pub fn x(self) -> f32 {
            self.0[0]
        }
        #[inline(always)]
        pub fn y(self) -> f32 {
            self.0[1]
        }
        #[inline(always)]
        pub fn z(self) -> f32 {
            self.0[2]
        }
        /// The x of all three, their y, their z. The fourth lanes mean nothing.
        #[inline(always)]
        pub fn transpose([a, b, c]: [Self; 3]) -> [Self; 3] {
            core::array::from_fn(|i| F32x4([a.0[i], b.0[i], c.0[i], c.0[i]]))
        }
        /// Lanes `I0` and `I1` of this, then `I2` and `I3` of `b`. `MASK` is `lanes(I0, I1, I2, I3)`.
        #[inline(always)]
        pub fn shuffle<const MASK: i32>(self, b: Self) -> Self {
            let i = |k: i32| (MASK >> (2 * k)) as usize & 3;
            F32x4([self.0[i(0)], self.0[i(1)], b.0[i(2)], b.0[i(3)]])
        }
        /// `floorf` of each lane.
        #[inline(always)]
        pub fn floor(self) -> Self {
            F32x4(self.0.map(|v: f32| crate::math_base::floorf(v)))
        }
        /// `float_to_int` of each lane.
        #[inline(always)]
        pub fn to_int(self) -> I32x4 {
            I32x4(self.0.map(crate::math_base::float_to_int))
        }
        /// Turns the bits that are set in `b`.
        #[inline(always)]
        pub fn xor_bits(self, b: I32x4) -> Self {
            F32x4(core::array::from_fn(|i| f32::from_bits(self.0[i].to_bits() ^ b.0[i] as u32)))
        }
    }

    #[derive(Clone, Copy)]
    pub struct I32x4([i32; 4]);

    #[allow(clippy::should_implement_trait)]
    impl I32x4 {
        #[inline(always)]
        fn each(self, b: Self, f: impl Fn(i32, i32) -> i32) -> Self {
            I32x4(core::array::from_fn(|i| f(self.0[i], b.0[i])))
        }
        #[inline(always)]
        pub fn new(x: i32, y: i32, z: i32, w: i32) -> Self {
            I32x4([x, y, z, w])
        }
        #[inline(always)]
        pub fn splat(i: i32) -> Self {
            I32x4([i; 4])
        }
        #[inline(always)]
        pub fn to_array(self) -> [i32; 4] {
            self.0
        }
        #[inline(always)]
        pub fn add(self, b: Self) -> Self {
            self.each(b, i32::wrapping_add)
        }
        #[inline(always)]
        pub fn sub(self, b: Self) -> Self {
            self.each(b, i32::wrapping_sub)
        }
        #[inline(always)]
        pub fn and(self, b: Self) -> Self {
            self.each(b, |a, b| a & b)
        }
        #[inline(always)]
        pub fn or(self, b: Self) -> Self {
            self.each(b, |a, b| a | b)
        }
        #[inline(always)]
        pub fn xor(self, b: Self) -> Self {
            self.each(b, |a, b| a ^ b)
        }
        /// `n` from 0 to 31.
        #[inline(always)]
        pub fn shl(self, n: i32) -> Self {
            I32x4(self.0.map(|a| a << n))
        }
        /// Shifts zeros in from the left; `n` from 0 to 31.
        #[inline(always)]
        pub fn srl(self, n: i32) -> Self {
            I32x4(self.0.map(|a| (a as u32 >> n) as i32))
        }
        /// All bits of a lane are set where it is less, and none where it is not.
        #[inline(always)]
        pub fn lt(self, b: Self) -> Self {
            self.each(b, |a, b| -((a < b) as i32))
        }
        /// All bits of a lane are set where it is equal, and none where it is not.
        #[inline(always)]
        pub fn eq(self, b: Self) -> Self {
            self.each(b, |a, b| -((a == b) as i32))
        }
        /// The bits of `a` that are set here, and those of `b` that are not.
        #[inline(always)]
        pub fn select(self, a: F32x4, b: F32x4) -> F32x4 {
            let bits = |mask: i32, a: f32, b: f32| (mask as u32 & a.to_bits()) | (!mask as u32 & b.to_bits());
            F32x4(core::array::from_fn(|i| f32::from_bits(bits(self.0[i], a.0[i], b.0[i]))))
        }
        /// Lanes `I0` and `I1` of this, then `I2` and `I3` of `b`. `MASK` is `lanes(I0, I1, I2, I3)`.
        #[inline(always)]
        pub fn shuffle<const MASK: i32>(self, b: Self) -> Self {
            let i = |k: i32| (MASK >> (2 * k)) as usize & 3;
            I32x4([self.0[i(0)], self.0[i(1)], b.0[i(2)], b.0[i(3)]])
        }
    }
}

/// The mask of `shuffle`: which lanes, in the order of the result.
#[inline(always)]
pub const fn lanes(i0: i32, i1: i32, i2: i32, i3: i32) -> i32 {
    i0 | (i1 << 2) | (i2 << 4) | (i3 << 6)
}

/* The operators, for formulas that stand as in the original. */
macro_rules! operator {
    ($T:ident: $($Op:ident $f:ident)+) => {$(
        impl core::ops::$Op for $T {
            type Output = $T;
            #[inline(always)]
            fn $f(self, b: $T) -> $T {
                <$T>::$f(self, b)
            }
        }
    )+};
}
macro_rules! assign {
    ($($Op:ident $f:ident $g:ident)+) => {$(
        impl core::ops::$Op for I32x4 {
            #[inline(always)]
            fn $f(&mut self, b: I32x4) {
                *self = self.$g(b);
            }
        }
    )+};
}
operator!(F32x4: Add add Sub sub Mul mul);
operator!(I32x4: Add add Sub sub);
assign!(AddAssign add_assign add SubAssign sub_assign sub BitXorAssign bitxor_assign xor);

impl From<Int4> for I32x4 {
    #[inline(always)]
    fn from(a: Int4) -> Self {
        I32x4::new(a.x, a.y, a.z, a.w)
    }
}

impl From<I32x4> for Int4 {
    #[inline(always)]
    fn from(a: I32x4) -> Self {
        let [x, y, z, w] = a.to_array();
        make_int4(x, y, z, w)
    }
}

impl From<Float4> for F32x4 {
    #[inline(always)]
    fn from(a: Float4) -> Self {
        F32x4::new(a.x, a.y, a.z, a.w)
    }
}

impl From<Float3> for F32x4 {
    #[inline(always)]
    fn from(a: Float3) -> Self {
        F32x4::new(a.x, a.y, a.z, a.w)
    }
}

#[cfg(test)]
mod tests {
    use crate::overload::{max, min};

    /// Bits of a float; all NaN count as equal.
    fn bits(f: f32) -> u32 {
        if f.is_nan() { 0x7fc0_0000 } else { f.to_bits() }
    }

    const AWKWARD: [f32; 16] = [
        0.0, -0.0, 1.0, -1.0, 1.5, -3.25, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX, f32::MIN, f32::MIN_POSITIVE,
        1e-45, -1e-45, 1e-30, 1.000_000_1,
    ];

    /* Every operation, for one of the two versions: `a` and `b` in lane i, other numbers in the other lanes. */
    macro_rules! check_version {
        ($name:ident, $V:ty) => {
            #[test]
            fn $name() {
                type V = $V;
                let lanes = |v: V| [v.x(), v.y(), v.z(), v.zwzw().y()].map(bits);
                let mut next = 0u32;
                for (i, a) in AWKWARD.into_iter().enumerate() {
                    for (j, b) in AWKWARD.into_iter().enumerate() {
                        next += 1;
                        let c = f32::from_bits(next.wrapping_mul(0x9e37_79b9));
                        let d = AWKWARD[(i * 7 + j * 3 + 1) % 16];
                        let (p, q) = ([a, b, c, d], [b, d, a, c]);
                        let (vp, vq) = (V::new(p[0], p[1], p[2], p[3]), V::new(q[0], q[1], q[2], q[3]));
                        let each = |f: &dyn Fn(f32, f32) -> f32| -> [u32; 4] { core::array::from_fn(|i| bits(f(p[i], q[i]))) };
                        assert_eq!(lanes(vp), p.map(bits));
                        assert_eq!(lanes(V::splat(a)), [a; 4].map(bits));
                        assert_eq!(lanes(vp.add(vq)), each(&|a, b| a + b), "{p:?} + {q:?}");
                        assert_eq!(lanes(vp.sub(vq)), each(&|a, b| a - b), "{p:?} - {q:?}");
                        assert_eq!(lanes(vp.mul(vq)), each(&|a, b| a * b), "{p:?} * {q:?}");
                        assert_eq!(lanes(vp.min(vq)), each(&|a, b| min(a, b)), "min {p:?} {q:?}");
                        assert_eq!(lanes(vp.max(vq)), each(&|a, b| max(a, b)), "max {p:?} {q:?}");
                        let ge: i32 = (0..4).map(|i| ((p[i] >= q[i]) as i32) << i).sum();
                        assert_eq!(vp.ge(vq), ge, "{p:?} >= {q:?}");
                        assert_eq!(lanes(vp.zwzw()), [c, d, c, d].map(bits));
                        assert_eq!(lanes(vp.zxy())[..3], [c, a, b].map(bits));
                        let r = [d, c, b, a];
                        let turned = V::transpose([vp, vq, V::new(r[0], r[1], r[2], r[3])]);
                        for k in 0..3 {
                            assert_eq!(lanes(turned[k])[..3], [p[k], q[k], r[k]].map(bits), "transpose {k}");
                        }
                    }
                }
            }
        };
    }

    #[cfg(target_arch = "x86_64")]
    check_version!(instructions_give_the_bits_of_f32, super::sse::F32x4);
    check_version!(arrays_give_the_bits_of_f32, super::plain::F32x4);

    /* The operations of `I32x4` and those that go from one to the other, in the same way. */
    macro_rules! check_whole_numbers {
        ($name:ident, $version:ident) => {
            #[test]
            fn $name() {
                use super::$version::{F32x4, I32x4};
                const { assert!(super::lanes(2, 0, 3, 1) == 0b01_11_00_10) };
                const MASK: i32 = super::lanes(2, 0, 3, 1);
                let floats = |v: F32x4| [v.x(), v.y(), v.z(), v.zwzw().y()].map(bits);
                let mut seed = 1u32;
                let mut next = || {
                    seed = seed.wrapping_mul(747796405).wrapping_add(2891336453);
                    let word = (seed >> ((seed >> 28) + 4)) ^ seed;
                    match word % 5 {
                        0 => (word >> 8) as i32 % 4,
                        1 => [i32::MIN, i32::MAX, -1, 0][(word >> 8) as usize % 4],
                        _ => word.wrapping_mul(277803737) as i32,
                    }
                };
                for step in 0..20000 {
                    let (p, q): ([i32; 4], [i32; 4]) = (core::array::from_fn(|_| next()), core::array::from_fn(|_| next()));
                    let (vp, vq) = (I32x4::new(p[0], p[1], p[2], p[3]), I32x4::new(q[0], q[1], q[2], q[3]));
                    let each = |f: &dyn Fn(i32, i32) -> i32| -> [i32; 4] { core::array::from_fn(|i| f(p[i], q[i])) };
                    let all = |yes: bool| if yes { -1 } else { 0 };
                    assert_eq!(vp.to_array(), p);
                    assert_eq!(I32x4::splat(p[0]).to_array(), [p[0]; 4]);
                    assert_eq!(vp.add(vq).to_array(), each(&|a, b| a.wrapping_add(b)));
                    assert_eq!(vp.sub(vq).to_array(), each(&|a, b| a.wrapping_sub(b)));
                    assert_eq!(vp.and(vq).to_array(), each(&|a, b| a & b));
                    assert_eq!(vp.or(vq).to_array(), each(&|a, b| a | b));
                    assert_eq!(vp.xor(vq).to_array(), each(&|a, b| a ^ b));
                    assert_eq!(vp.shl(step % 32).to_array(), p.map(|a| a << (step % 32)));
                    assert_eq!(vp.srl(step % 32).to_array(), p.map(|a| (a as u32 >> (step % 32)) as i32));
                    assert_eq!(vp.lt(vq).to_array(), each(&|a, b| all(a < b)));
                    assert_eq!(vp.eq(vq).to_array(), each(&|a, b| all(a == b)));
                    assert_eq!(vp.shuffle::<MASK>(vq).to_array(), [p[2], p[0], q[3], q[1]]);

                    let float = |i: usize, w: i32| if w % 3 == 0 { AWKWARD[i * 4 + (w as usize >> 4) % 4] } else { f32::from_bits(w as u32) };
                    let (f, g): ([f32; 4], [f32; 4]) =
                        (core::array::from_fn(|i| float(i, p[i])), core::array::from_fn(|i| float(i, q[i])));
                    let (vf, vg) = (F32x4::new(f[0], f[1], f[2], f[3]), F32x4::new(g[0], g[1], g[2], g[3]));
                    assert_eq!(floats(vf.floor()), f.map(|a| bits(a.floor())), "{f:?}");
                    assert_eq!(vf.to_int().to_array(), f.map(crate::math_base::float_to_int), "{f:?}");
                    assert_eq!(floats(vf.shuffle::<MASK>(vg)), [f[2], f[0], g[3], g[1]].map(bits));
                    let turned: [u32; 4] = core::array::from_fn(|i| bits(f32::from_bits(f[i].to_bits() ^ q[i] as u32)));
                    assert_eq!(floats(vf.xor_bits(vq)), turned);
                    let chosen: [u32; 4] = core::array::from_fn(|i| bits(if p[i] < q[i] { f[i] } else { g[i] }));
                    assert_eq!(floats(vp.lt(vq).select(vf, vg)), chosen);
                }
            }
        };
    }

    #[cfg(target_arch = "x86_64")]
    check_whole_numbers!(instructions_give_the_bits_of_i32, sse);
    check_whole_numbers!(arrays_give_the_bits_of_i32, plain);
}
