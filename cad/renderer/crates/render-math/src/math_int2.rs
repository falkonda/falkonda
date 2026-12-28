/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_int2.h`. Sums and products wrap around like the processor's.

use crate::types_int2::{Int2, make_int2};
use core::ops::{Add, AddAssign, BitAnd, BitXor, Div, Mul, Shr, Sub};

macro_rules! op {
    ($Op:ident $f:ident $a:ident $b:ident => $e:expr) => {
        impl $Op for Int2 {
            type Output = Int2;
            #[inline(always)]
            fn $f(self, o: Int2) -> Int2 {
                let g = |$a: i32, $b: i32| $e;
                make_int2(g(self.x, o.x), g(self.y, o.y))
            }
        }
    };
}

op!(Add add a b => a.wrapping_add(b));
op!(Sub sub a b => a.wrapping_sub(b));
op!(Mul mul a b => a.wrapping_mul(b));
op!(Div div a b => a / b);
op!(BitAnd bitand a b => a & b);
op!(BitXor bitxor a b => a ^ b);

impl AddAssign for Int2 {
    #[inline(always)]
    fn add_assign(&mut self, b: Int2) {
        *self = *self + b;
    }
}

impl Shr<i32> for Int2 {
    type Output = Int2;
    #[inline(always)]
    fn shr(self, i: i32) -> Int2 {
        make_int2(self.x >> i, self.y >> i)
    }
}
