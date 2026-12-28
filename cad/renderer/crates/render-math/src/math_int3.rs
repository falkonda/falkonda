/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_int3.h`. Sums and products wrap around like the processor's.

use crate::overload::{Clamp, MinMax, max, min};
use crate::types_int3::{Int3, make_int3, make_int3_i};
use core::ops::{Add, BitAnd, BitXor, Mul, Shr, Sub};

/// All four lanes, as `_mm_*` does.
macro_rules! lanes {
    ($Op:ident $f:ident $a:ident $b:ident => $e:expr) => {
        impl $Op for Int3 {
            type Output = Int3;
            #[inline(always)]
            fn $f(self, o: Int3) -> Int3 {
                let g = |$a: i32, $b: i32| $e;
                Int3 { x: g(self.x, o.x), y: g(self.y, o.y), z: g(self.z, o.z), w: g(self.w, o.w) }
            }
        }
    };
}

/// Three lanes and w = 0, as `make_int3(x, y, z)` does.
macro_rules! xyz {
    ($Op:ident $f:ident $a:ident $b:ident => $e:expr) => {
        impl $Op for Int3 {
            type Output = Int3;
            #[inline(always)]
            fn $f(self, o: Int3) -> Int3 {
                let g = |$a: i32, $b: i32| $e;
                make_int3(g(self.x, o.x), g(self.y, o.y), g(self.z, o.z))
            }
        }
    };
}

lanes!(Add add a b => a.wrapping_add(b));
lanes!(Sub sub a b => a.wrapping_sub(b));
xyz!(Mul mul a b => a.wrapping_mul(b));
xyz!(BitAnd bitand a b => a & b);
xyz!(BitXor bitxor a b => a ^ b);

impl Shr<i32> for Int3 {
    type Output = Int3;
    #[inline(always)]
    fn shr(self, i: i32) -> Int3 {
        make_int3(self.x >> i, self.y >> i, self.z >> i)
    }
}

impl BitAnd<i32> for Int3 {
    type Output = Int3;
    #[inline(always)]
    fn bitand(self, b: i32) -> Int3 {
        Int3 { x: self.x & b, y: self.y & b, z: self.z & b, w: self.w & b }
    }
}

impl PartialEq for Int3 {
    #[inline(always)]
    fn eq(&self, b: &Int3) -> bool {
        self.x == b.x && self.y == b.y && self.z == b.z
    }
}
impl Eq for Int3 {}

impl MinMax for Int3 {
    #[inline(always)]
    fn op_min(self, b: Int3) -> Int3 {
        Int3 { x: self.x.min(b.x), y: self.y.min(b.y), z: self.z.min(b.z), w: self.w.min(b.w) }
    }
    #[inline(always)]
    fn op_max(self, b: Int3) -> Int3 {
        Int3 { x: self.x.max(b.x), y: self.y.max(b.y), z: self.z.max(b.z), w: self.w.max(b.w) }
    }
}

/// `clamp(int3, int, int)`
impl Clamp<i32, i32> for Int3 {
    #[inline(always)]
    fn clamp(self, mn: i32, mx: i32) -> Int3 {
        min(max(self, make_int3_i(mn)), make_int3_i(mx))
    }
}

/// `clamp(int3, int3, int)`
impl Clamp<Int3, i32> for Int3 {
    #[inline(always)]
    fn clamp(self, mn: Int3, mx: i32) -> Int3 {
        min(max(self, mn), make_int3_i(mx))
    }
}

impl Int3 {
    /// `a < b` of the original: true if it holds for x, y and z.
    #[inline(always)]
    pub fn all_lt(self, b: Int3) -> bool {
        self.x < b.x && self.y < b.y && self.z < b.z
    }
}

/// `all(int3)`
#[inline(always)]
pub fn all(a: Int3) -> bool {
    a.x != 0 && a.y != 0 && a.z != 0
}
