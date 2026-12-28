/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_float2.h`.

use crate::math_base::{fabsf, floorf, fmodf, powf, sqrtf};
use crate::overload::*;
use crate::types_float2::{Float2, make_float2, make_float2_f};
use crate::types_float4::Float4;
use crate::types_int2::{Int2, make_int2};
use core::ops::*;

#[inline(always)]
pub const fn zero_float2() -> Float2 {
    make_float2(0.0, 0.0)
}

#[inline(always)]
pub const fn one_float2() -> Float2 {
    make_float2(1.0, 1.0)
}

impl MakeZero for Float2 {
    #[inline(always)]
    fn make_zero() -> Float2 {
        zero_float2()
    }
}

impl Neg for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn neg(self) -> Float2 {
        make_float2(-self.x, -self.y)
    }
}

macro_rules! op {
    ($Op:ident $f:ident $o:tt) => {
        impl $Op for Float2 {
            type Output = Float2;
            #[inline(always)]
            fn $f(self, b: Float2) -> Float2 {
                make_float2(self.x $o b.x, self.y $o b.y)
            }
        }
    };
}
op!(Add add +);
op!(Sub sub -);
op!(Mul mul *);
op!(Div div /);

impl Mul<f32> for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn mul(self, f: f32) -> Float2 {
        make_float2(self.x * f, self.y * f)
    }
}

impl Mul<Float2> for f32 {
    type Output = Float2;
    #[inline(always)]
    fn mul(self, a: Float2) -> Float2 {
        make_float2(a.x * self, a.y * self)
    }
}

impl Div<Float2> for f32 {
    type Output = Float2;
    #[inline(always)]
    fn div(self, a: Float2) -> Float2 {
        make_float2(self / a.x, self / a.y)
    }
}

/// Multiplies with `1 / f`, like the original.
impl Div<f32> for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn div(self, f: f32) -> Float2 {
        let invf = 1.0 / f;
        make_float2(self.x * invf, self.y * invf)
    }
}

impl Add<f32> for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn add(self, f: f32) -> Float2 {
        self + make_float2_f(f)
    }
}

impl Sub<f32> for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn sub(self, f: f32) -> Float2 {
        self - make_float2_f(f)
    }
}

macro_rules! assign {
    ($Op:ident $f:ident $B:ty, $o:tt) => {
        impl $Op<$B> for Float2 {
            #[inline(always)]
            fn $f(&mut self, b: $B) {
                *self = *self $o b;
            }
        }
    };
}
assign!(AddAssign add_assign Float2, +);
assign!(SubAssign sub_assign Float2, -);
assign!(MulAssign mul_assign Float2, *);
assign!(MulAssign mul_assign f32, *);
assign!(DivAssign div_assign Float2, /);
assign!(DivAssign div_assign f32, /);

impl Float2 {
    /// `a >= b`: 1 where it holds, 0 elsewhere.
    #[inline(always)]
    pub fn cmpge(self, b: Float2) -> Int2 {
        make_int2((self.x >= b.x) as i32, (self.y >= b.y) as i32)
    }
}

impl IsZero for Float2 {
    #[inline(always)]
    fn is_zero(self) -> bool {
        self.x == 0.0 && self.y == 0.0
    }
}

impl Dot for Float2 {
    type Output = f32;
    #[inline(always)]
    fn dot(self, b: Float2) -> f32 {
        self.x * b.x + self.y * b.y
    }
}

impl Average for Float2 {
    type Output = f32;
    #[inline(always)]
    fn average(self) -> f32 {
        (self.x + self.y) * (1.0 / 2.0)
    }
}

/// `a` where the mask is not 0.
impl Select<Int2> for Float2 {
    #[inline(always)]
    fn select(mask: Int2, a: Float2, b: Float2) -> Float2 {
        make_float2(if mask.x != 0 { a.x } else { b.x }, if mask.y != 0 { a.y } else { b.y })
    }
}

impl Len for Float2 {
    type Output = f32;
    #[inline(always)]
    fn len(self) -> f32 {
        sqrtf(dot(self, self))
    }
}

impl ReduceMin for Float2 {
    type Output = f32;
    #[inline(always)]
    fn reduce_min(self) -> f32 {
        min(self.x, self.y)
    }
}

impl ReduceMax for Float2 {
    type Output = f32;
    #[inline(always)]
    fn reduce_max(self) -> f32 {
        max(self.x, self.y)
    }
}

impl ReduceAdd for Float2 {
    type Output = f32;
    #[inline(always)]
    fn reduce_add(self) -> f32 {
        self.x + self.y
    }
}

impl LenSquared for Float2 {
    type Output = f32;
    #[inline(always)]
    fn len_squared(self) -> f32 {
        dot(self, self)
    }
}

impl SafeNormalize for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn safe_normalize(self) -> Float2 {
        let t = len(self);
        if t != 0.0 { self / t } else { self }
    }
}

impl Distance for Float2 {
    type Output = f32;
    #[inline(always)]
    fn distance(self, b: Float2) -> f32 {
        len(self - b)
    }
}

impl Cross for Float2 {
    type Output = f32;
    #[inline(always)]
    fn cross(self, b: Float2) -> f32 {
        self.x * b.y - self.y * b.x
    }
}

impl Normalize for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn normalize(self) -> Float2 {
        self / len(self)
    }
}

impl NormalizeLen for Float2 {
    type Output = (Float2, f32);
    #[inline(always)]
    fn normalize_len(self) -> (Float2, f32) {
        let t = len(self);
        (self / t, t)
    }
}

impl MinMax for Float2 {
    #[inline(always)]
    fn op_min(self, b: Float2) -> Float2 {
        make_float2(min(self.x, b.x), min(self.y, b.y))
    }
    #[inline(always)]
    fn op_max(self, b: Float2) -> Float2 {
        make_float2(max(self.x, b.x), max(self.y, b.y))
    }
}

impl Fmod<f32> for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn fmod(self, b: f32) -> Float2 {
        make_float2(fmodf(self.x, b), fmodf(self.y, b))
    }
}

impl Fabs for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn fabs(self) -> Float2 {
        make_float2(fabsf(self.x), fabsf(self.y))
    }
}

#[inline(always)]
pub fn as_float2(a: Float4) -> Float2 {
    make_float2(a.x, a.y)
}

impl Floor for Float2 {
    type Output = Float2;
    #[inline(always)]
    fn floor(self) -> Float2 {
        make_float2(floorf(self.x), floorf(self.y))
    }
}

#[inline(always)]
pub fn copy_v2_v2(r: &mut [f32], val: Float2) {
    r[0] = val.x;
    r[1] = val.y;
}

/// `power(float2, float)`
impl Power for Float2 {
    #[inline(always)]
    fn power(self, e: f32) -> Float2 {
        make_float2(powf(self.x, e), powf(self.y, e))
    }
}

#[inline(always)]
pub fn safe_divide_float2_float(a: Float2, b: f32) -> Float2 {
    if b != 0.0 { a / b } else { zero_float2() }
}
