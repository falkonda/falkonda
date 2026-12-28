/* SPDX-FileCopyrightText: 2011-2013 Intel Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_float4.h`.

#[cfg(target_arch = "nvptx64")]
use crate::no_std::{f32::Real as _, f64::Real as _};
use crate::math_base::{expf, fabsf, float_to_int, floorf, logf, powf, saturatef, sqrtf};
use crate::math_int4::lane;
use crate::overload::*;
use crate::types_float4::{Float4, make_float4, make_float4_f};
use crate::types_int3::Int3;
use crate::types_int4::{Int4, make_int4};
use core::ops::*;

#[inline(always)]
pub const fn zero_float4() -> Float4 {
    make_float4_f(0.0)
}

#[inline(always)]
pub const fn one_float4() -> Float4 {
    make_float4_f(1.0)
}

impl MakeZero for Float4 {
    #[inline(always)]
    fn make_zero() -> Float4 {
        zero_float4()
    }
}

/// `cast(float4)`: the same bits as whole numbers.
#[inline(always)]
pub fn cast_float4(a: Float4) -> Int4 {
    make_int4(a.x.to_bits() as i32, a.y.to_bits() as i32, a.z.to_bits() as i32, a.w.to_bits() as i32)
}

impl Neg for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn neg(self) -> Float4 {
        make_float4(-self.x, -self.y, -self.z, -self.w)
    }
}

macro_rules! op {
    ($Op:ident $f:ident $o:tt) => {
        impl $Op for Float4 {
            type Output = Float4;
            #[inline(always)]
            fn $f(self, b: Float4) -> Float4 {
                make_float4(self.x $o b.x, self.y $o b.y, self.z $o b.z, self.w $o b.w)
            }
        }
    };
}
op!(Add add +);
op!(Sub sub -);
op!(Mul mul *);
op!(Div div /);

impl Mul<f32> for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn mul(self, f: f32) -> Float4 {
        self * make_float4_f(f)
    }
}

impl Mul<Float4> for f32 {
    type Output = Float4;
    #[inline(always)]
    fn mul(self, a: Float4) -> Float4 {
        a * self
    }
}

impl Div<Float4> for f32 {
    type Output = Float4;
    #[inline(always)]
    fn div(self, a: Float4) -> Float4 {
        make_float4_f(self) / a
    }
}

/// Multiplies with `1 / f`, like the original (unlike `Float3 / f32`).
impl Div<f32> for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn div(self, f: f32) -> Float4 {
        self * (1.0 / f)
    }
}

impl Add<f32> for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn add(self, f: f32) -> Float4 {
        self + make_float4_f(f)
    }
}

impl Sub<f32> for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn sub(self, f: f32) -> Float4 {
        self - make_float4_f(f)
    }
}

macro_rules! assign {
    ($Op:ident $f:ident $B:ty, $o:tt) => {
        impl $Op<$B> for Float4 {
            #[inline(always)]
            fn $f(&mut self, b: $B) {
                *self = *self $o b;
            }
        }
    };
}
assign!(AddAssign add_assign Float4, +);
assign!(SubAssign sub_assign Float4, -);
assign!(MulAssign mul_assign Float4, *);
assign!(MulAssign mul_assign f32, *);
assign!(DivAssign div_assign Float4, /);
assign!(DivAssign div_assign f32, /);

impl Float4 {
    /// `a < b`: -1 where it holds, 0 elsewhere.
    #[inline(always)]
    pub fn cmplt(self, b: Float4) -> Int4 {
        make_int4(lane(self.x < b.x), lane(self.y < b.y), lane(self.z < b.z), lane(self.w < b.w))
    }
    /// `a >= b`
    #[inline(always)]
    pub fn cmpge(self, b: Float4) -> Int4 {
        make_int4(lane(self.x >= b.x), lane(self.y >= b.y), lane(self.z >= b.z), lane(self.w >= b.w))
    }
    /// `a > b`
    #[inline(always)]
    pub fn cmpgt(self, b: Float4) -> Int4 {
        make_int4(lane(self.x > b.x), lane(self.y > b.y), lane(self.z > b.z), lane(self.w > b.w))
    }
    /// `a <= b`
    #[inline(always)]
    pub fn cmple(self, b: Float4) -> Int4 {
        make_int4(lane(self.x <= b.x), lane(self.y <= b.y), lane(self.z <= b.z), lane(self.w <= b.w))
    }
}

/// Exclusive or of the bits.
impl BitXor for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn bitxor(self, b: Float4) -> Float4 {
        __int4_as_float4(__float4_as_int4(self) ^ __float4_as_int4(b))
    }
}

impl MinMax for Float4 {
    #[inline(always)]
    fn op_min(self, b: Float4) -> Float4 {
        make_float4(min(self.x, b.x), min(self.y, b.y), min(self.z, b.z), min(self.w, b.w))
    }
    #[inline(always)]
    fn op_max(self, b: Float4) -> Float4 {
        make_float4(max(self.x, b.x), max(self.y, b.y), max(self.z, b.z), max(self.w, b.w))
    }
}

/// `a * b + c`, rounded twice: the plain kernel does not fuse. For `f32` and `Float4`.
#[inline(always)]
pub fn madd<T: Mul<Output = T> + Add<Output = T>>(a: T, b: T, c: T) -> T {
    a * b + c
}

/// `a * b - c`, rounded twice.
#[inline(always)]
pub fn msub<T: Mul<Output = T> + Sub<Output = T>>(a: T, b: T, c: T) -> T {
    a * b - c
}

/// `shuffle<i0, i1, i2, i3>(a)`
#[inline(always)]
pub fn shuffle<const I0: usize, const I1: usize, const I2: usize, const I3: usize>(a: Float4) -> Float4 {
    shuffle2::<I0, I1, I2, I3>(a, a)
}

/// `shuffle<i0, i1, i2, i3>(a, b)`: two lanes of a, then two lanes of b.
#[inline(always)]
pub fn shuffle2<const I0: usize, const I1: usize, const I2: usize, const I3: usize>(a: Float4, b: Float4) -> Float4 {
    let (a, b) = ([a.x, a.y, a.z, a.w], [b.x, b.y, b.z, b.w]);
    make_float4(a[I0], a[I1], b[I2], b[I3])
}

/// `shuffle<i0>(a)`: one lane everywhere.
#[inline(always)]
pub fn shuffle1<const I0: usize>(a: Float4) -> Float4 {
    make_float4_f([a.x, a.y, a.z, a.w][I0])
}

/// `extract<i>(a)`
#[inline(always)]
pub fn extract<const I: usize>(a: Float4) -> f32 {
    [a.x, a.y, a.z, a.w][I]
}

impl ReduceAdd for Float4 {
    type Output = f32;
    #[inline(always)]
    fn reduce_add(self) -> f32 {
        (self.x + self.y) + (self.z + self.w)
    }
}

impl ReduceMin for Float4 {
    type Output = f32;
    /// The order of arguments is that of the original's shuffles; it decides what comes out when a lane is NaN.
    #[inline(always)]
    fn reduce_min(self) -> f32 {
        min(min(self.w, self.z), min(self.y, self.x))
    }
}

impl ReduceMax for Float4 {
    type Output = f32;
    #[inline(always)]
    fn reduce_max(self) -> f32 {
        max(max(self.w, self.z), max(self.y, self.x))
    }
}

impl Dot for Float4 {
    type Output = f32;
    /// `_mm_dp_ps` adds in pairs.
    #[inline(always)]
    fn dot(self, b: Float4) -> f32 {
        (self.x * b.x + self.y * b.y) + (self.z * b.z + self.w * b.w)
    }
}

impl Len for Float4 {
    type Output = f32;
    #[inline(always)]
    fn len(self) -> f32 {
        sqrtf(dot(self, self))
    }
}

impl LenSquared for Float4 {
    type Output = f32;
    #[inline(always)]
    fn len_squared(self) -> f32 {
        dot(self, self)
    }
}

impl Distance for Float4 {
    type Output = f32;
    #[inline(always)]
    fn distance(self, b: Float4) -> f32 {
        len(self - b)
    }
}

impl Sqrt for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn sqrt(self) -> Float4 {
        make_float4(sqrtf(self.x), sqrtf(self.y), sqrtf(self.z), sqrtf(self.w))
    }
}

impl Cross for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn cross(self, b: Float4) -> Float4 {
        shuffle::<1, 2, 0, 0>(self) * shuffle::<2, 0, 1, 0>(b) - shuffle::<2, 0, 1, 0>(self) * shuffle::<1, 2, 0, 0>(b)
    }
}

impl IsZero for Float4 {
    #[inline(always)]
    fn is_zero(self) -> bool {
        self == zero_float4()
    }
}

impl Average for Float4 {
    type Output = f32;
    #[inline(always)]
    fn average(self) -> f32 {
        reduce_add(self) * 0.25
    }
}

impl Normalize for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn normalize(self) -> Float4 {
        self / len(self)
    }
}

impl SafeNormalize for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn safe_normalize(self) -> Float4 {
        let t = len(self);
        if t != 0.0 { self / t } else { self }
    }
}

impl Fabs for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn fabs(self) -> Float4 {
        make_float4(fabsf(self.x), fabsf(self.y), fabsf(self.z), fabsf(self.w))
    }
}

/// `a - trunc(a / b) * b`, not the exact remainder.
impl Fmod<f32> for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn fmod(self, b: f32) -> Float4 {
        let q = self / b;
        let iquot = make_float4(q.x.trunc(), q.y.trunc(), q.z.trunc(), q.w.trunc());
        self - iquot * make_float4_f(b)
    }
}

impl Floor for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn floor(self) -> Float4 {
        make_float4(floorf(self.x), floorf(self.y), floorf(self.z), floorf(self.w))
    }
}

/// `floorfrac(float4, int4 *)`
#[inline(always)]
pub fn floorfrac_float4(x: Float4, i: &mut Int4) -> Float4 {
    let f = floor(x);
    *i = make_int4(float_to_int(f.x), float_to_int(f.y), float_to_int(f.z), float_to_int(f.w));
    x - f
}

impl Saturate for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn saturate(self) -> Float4 {
        make_float4(saturatef(self.x), saturatef(self.y), saturatef(self.z), saturatef(self.w))
    }
}

/// The original fills w from z, not from w. Kept.
impl Exp for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn exp(self) -> Float4 {
        let z = expf(self.z);
        make_float4(expf(self.x), expf(self.y), z, z)
    }
}

/// The original fills w from z, not from w. Kept.
impl Log for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn log(self) -> Float4 {
        let z = logf(self.z);
        make_float4(logf(self.x), logf(self.y), z, z)
    }
}

/// The sign bit of each mask lane decides (`_mm_blendv_ps`).
impl Select<Int4> for Float4 {
    #[inline(always)]
    fn select(mask: Int4, a: Float4, b: Float4) -> Float4 {
        make_float4(
            if mask.x < 0 { a.x } else { b.x },
            if mask.y < 0 { a.y } else { b.y },
            if mask.z < 0 { a.z } else { b.z },
            if mask.w < 0 { a.w } else { b.w },
        )
    }
}

impl Select<Int3> for Float4 {
    #[inline(always)]
    fn select(mask: Int3, a: Float4, b: Float4) -> Float4 {
        select(make_int4(mask.x, mask.y, mask.z, mask.w), a, b)
    }
}

/// The first four values of `v`.
#[inline(always)]
pub fn load_float4(v: &[f32]) -> Float4 {
    make_float4(v[0], v[1], v[2], v[3])
}

/// `safe_divide(float4, float)`
impl SafeDivide<f32> for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn safe_divide(self, b: f32) -> Float4 {
        if b != 0.0 { self / b } else { zero_float4() }
    }
}

impl SafeDivide for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn safe_divide(self, b: Float4) -> Float4 {
        make_float4(
            safe_divide(self.x, b.x),
            safe_divide(self.y, b.y),
            safe_divide(self.z, b.z),
            safe_divide(self.w, b.w),
        )
    }
}

impl IsfiniteSafe for Float4 {
    #[inline(always)]
    fn isfinite_safe(self) -> bool {
        isfinite_safe(self.x) && isfinite_safe(self.y) && isfinite_safe(self.z) && isfinite_safe(self.w)
    }
}

impl EnsureFinite for Float4 {
    type Output = Float4;
    #[inline(always)]
    fn ensure_finite(self) -> Float4 {
        make_float4(ensure_finite(self.x), ensure_finite(self.y), ensure_finite(self.z), ensure_finite(self.w))
    }
}

/// `power(float4, float)`
impl Power for Float4 {
    #[inline(always)]
    fn power(self, e: f32) -> Float4 {
        make_float4(powf(self.x, e), powf(self.y, e), powf(self.z, e), powf(self.w, e))
    }
}

/// The same bits as whole numbers.
#[inline(always)]
pub fn __float4_as_int4(f: Float4) -> Int4 {
    cast_float4(f)
}

/// The same bits as floats.
#[inline(always)]
pub fn __int4_as_float4(i: Int4) -> Float4 {
    crate::math_int4::cast_int4(i)
}

#[inline(always)]
pub fn copy_v4_v4(r: &mut [f32], val: Float4) {
    r[0] = val.x;
    r[1] = val.y;
    r[2] = val.z;
    r[3] = val.w;
}
