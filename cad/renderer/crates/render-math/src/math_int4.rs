/* SPDX-FileCopyrightText: 2011-2013 Intel Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_int4.h`. Sums and products wrap around like the processor's. Comparisons give lane masks: -1
//! where they hold, 0 elsewhere.

use crate::overload::{MinMax, Select};
use crate::types_float4::{Float4, make_float4};
use crate::types_int4::{Int4, make_int4, make_int4_i};
use core::ops::*;

macro_rules! op {
    ($Op:ident $f:ident $Asg:ident $g:ident $a:ident $b:ident => $e:expr) => {
        impl $Op for Int4 {
            type Output = Int4;
            #[inline(always)]
            fn $f(self, o: Int4) -> Int4 {
                let h = |$a: i32, $b: i32| $e;
                make_int4(h(self.x, o.x), h(self.y, o.y), h(self.z, o.z), h(self.w, o.w))
            }
        }
        impl $Asg for Int4 {
            #[inline(always)]
            fn $g(&mut self, o: Int4) {
                *self = $Op::$f(*self, o);
            }
        }
    };
}

op!(Add add AddAssign add_assign a b => a.wrapping_add(b));
op!(Sub sub SubAssign sub_assign a b => a.wrapping_sub(b));
op!(Mul mul MulAssign mul_assign a b => a.wrapping_mul(b));
op!(BitAnd bitand BitAndAssign bitand_assign a b => a & b);
op!(BitOr bitor BitOrAssign bitor_assign a b => a | b);
op!(BitXor bitxor BitXorAssign bitxor_assign a b => a ^ b);

macro_rules! scalar {
    ($Op:ident $f:ident $Asg:ident $g:ident) => {
        impl $Op<i32> for Int4 {
            type Output = Int4;
            #[inline(always)]
            fn $f(self, b: i32) -> Int4 {
                $Op::$f(self, make_int4_i(b))
            }
        }
        impl $Op<Int4> for i32 {
            type Output = Int4;
            #[inline(always)]
            fn $f(self, b: Int4) -> Int4 {
                $Op::$f(make_int4_i(self), b)
            }
        }
        impl $Asg<i32> for Int4 {
            #[inline(always)]
            fn $g(&mut self, b: i32) {
                *self = $Op::$f(*self, b);
            }
        }
    };
}
scalar!(BitAnd bitand BitAndAssign bitand_assign);
scalar!(BitOr bitor BitOrAssign bitor_assign);
scalar!(BitXor bitxor BitXorAssign bitxor_assign);

impl Shr<i32> for Int4 {
    type Output = Int4;
    #[inline(always)]
    fn shr(self, i: i32) -> Int4 {
        make_int4(self.x >> i, self.y >> i, self.z >> i, self.w >> i)
    }
}

impl Shl<i32> for Int4 {
    type Output = Int4;
    #[inline(always)]
    fn shl(self, i: i32) -> Int4 {
        make_int4(self.x << i, self.y << i, self.z << i, self.w << i)
    }
}

impl ShrAssign<i32> for Int4 {
    #[inline(always)]
    fn shr_assign(&mut self, i: i32) {
        *self = *self >> i;
    }
}

impl ShlAssign<i32> for Int4 {
    #[inline(always)]
    fn shl_assign(&mut self, i: i32) {
        *self = *self << i;
    }
}

/// -1 if set, 0 if not: one lane of a mask.
#[inline(always)]
pub(crate) const fn lane(b: bool) -> i32 {
    -(b as i32)
}

impl Int4 {
    /// `a < b`
    #[inline(always)]
    pub fn cmplt(self, b: Int4) -> Int4 {
        make_int4(lane(self.x < b.x), lane(self.y < b.y), lane(self.z < b.z), lane(self.w < b.w))
    }
    /// `a > b`
    #[inline(always)]
    pub fn cmpgt(self, b: Int4) -> Int4 {
        b.cmplt(self)
    }
    /// `a >= b`
    #[inline(always)]
    pub fn cmpge(self, b: Int4) -> Int4 {
        make_int4(lane(self.x >= b.x), lane(self.y >= b.y), lane(self.z >= b.z), lane(self.w >= b.w))
    }
    /// `a == b`
    #[inline(always)]
    pub fn cmpeq(self, b: Int4) -> Int4 {
        make_int4(lane(self.x == b.x), lane(self.y == b.y), lane(self.z == b.z), lane(self.w == b.w))
    }
}

/// Shift right, filling with zeros.
#[inline(always)]
pub fn srl(a: Int4, i: i32) -> Int4 {
    let f = |v: i32| ((v as u32) >> i) as i32;
    make_int4(f(a.x), f(a.y), f(a.z), f(a.w))
}

impl MinMax for Int4 {
    #[inline(always)]
    fn op_min(self, b: Int4) -> Int4 {
        make_int4(self.x.min(b.x), self.y.min(b.y), self.z.min(b.z), self.w.min(b.w))
    }
    #[inline(always)]
    fn op_max(self, b: Int4) -> Int4 {
        make_int4(self.x.max(b.x), self.y.max(b.y), self.z.max(b.z), self.w.max(b.w))
    }
}

/// Bit by bit: `(mask & a) | (~mask & b)`.
impl Select<Int4> for Int4 {
    #[inline(always)]
    fn select(mask: Int4, a: Int4, b: Int4) -> Int4 {
        (mask & a) | andnot(mask, b)
    }
}

/// `~a & b`
#[inline(always)]
pub fn andnot(a: Int4, b: Int4) -> Int4 {
    make_int4(!a.x & b.x, !a.y & b.y, !a.z & b.z, !a.w & b.w)
}

/// The first four values of `v`.
#[inline(always)]
pub fn load_int4(v: &[i32]) -> Int4 {
    make_int4(v[0], v[1], v[2], v[3])
}

/// `cast(int4)`: the same bits as floats.
#[inline(always)]
pub fn cast_int4(a: Int4) -> Float4 {
    make_float4(
        f32::from_bits(a.x as u32),
        f32::from_bits(a.y as u32),
        f32::from_bits(a.z as u32),
        f32::from_bits(a.w as u32),
    )
}

/// `shuffle<i0, i1, i2, i3>(a)`
#[inline(always)]
pub fn shuffle_int4<const I0: usize, const I1: usize, const I2: usize, const I3: usize>(a: Int4) -> Int4 {
    shuffle2_int4::<I0, I1, I2, I3>(a, a)
}

/// `shuffle<i0, i1, i2, i3>(a, b)`: two lanes of a, then two lanes of b.
#[inline(always)]
pub fn shuffle2_int4<const I0: usize, const I1: usize, const I2: usize, const I3: usize>(a: Int4, b: Int4) -> Int4 {
    let (a, b) = ([a.x, a.y, a.z, a.w], [b.x, b.y, b.z, b.w]);
    make_int4(a[I0], a[I1], b[I2], b[I3])
}
