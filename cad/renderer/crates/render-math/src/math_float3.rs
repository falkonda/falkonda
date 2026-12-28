/* SPDX-FileCopyrightText: 2011-2013 Intel Corporation
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_float3.h`.

use crate::math_base::*;
use crate::math_int4::lane;
use crate::overload::*;
use crate::types_float2::{Float2, make_float2};
use crate::types_float3::{Float3, PackedFloat3, make_float3, make_float3_f};
use crate::types_int3::Int3;
use crate::types_int4::Int4;
use crate::types_uint3::{Uint3, make_uint3};
use core::ops::*;

#[inline(always)]
pub const fn zero_float3() -> Float3 {
    make_float3_f(0.0)
}

#[inline(always)]
pub const fn one_float3() -> Float3 {
    make_float3(1.0, 1.0, 1.0)
}

impl MakeZero for Float3 {
    #[inline(always)]
    fn make_zero() -> Float3 {
        zero_float3()
    }
}

#[inline(always)]
pub fn reciprocal(a: Float3) -> Float3 {
    1.0 / a
}

impl Neg for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn neg(self) -> Float3 {
        Float3 { x: -self.x, y: -self.y, z: -self.z, w: -self.w }
    }
}

macro_rules! op {
    ($Op:ident $f:ident $o:tt) => {
        impl $Op for Float3 {
            type Output = Float3;
            #[inline(always)]
            fn $f(self, b: Float3) -> Float3 {
                Float3 { x: self.x $o b.x, y: self.y $o b.y, z: self.z $o b.z, w: self.w $o b.w }
            }
        }
        impl $Op<f32> for Float3 {
            type Output = Float3;
            #[inline(always)]
            fn $f(self, b: f32) -> Float3 {
                self $o make_float3_f(b)
            }
        }
        impl $Op<Float3> for f32 {
            type Output = Float3;
            #[inline(always)]
            fn $f(self, b: Float3) -> Float3 {
                make_float3_f(self) $o b
            }
        }
    };
}
op!(Add add +);
op!(Sub sub -);
op!(Mul mul *);
/* `float3 / float` is a true division in the SSE version, unlike `float2 / float` and `float4 / float`. */
op!(Div div /);

macro_rules! assign {
    ($Op:ident $f:ident $B:ty, $o:tt) => {
        impl $Op<$B> for Float3 {
            #[inline(always)]
            fn $f(&mut self, b: $B) {
                *self = *self $o b;
            }
        }
    };
}
assign!(AddAssign add_assign Float3, +);
assign!(SubAssign sub_assign Float3, -);
assign!(MulAssign mul_assign Float3, *);
assign!(MulAssign mul_assign f32, *);
assign!(DivAssign div_assign Float3, /);

/// `a /= f` multiplies with `1 / f`: not the same bits as `a = a / f`. The original is so.
impl DivAssign<f32> for Float3 {
    #[inline(always)]
    fn div_assign(&mut self, f: f32) {
        let invf = 1.0 / f;
        *self = *self * invf;
    }
}

macro_rules! packed_assign {
    ($Op:ident $f:ident $B:ty, $o:tt) => {
        impl $Op<$B> for PackedFloat3 {
            #[inline(always)]
            fn $f(&mut self, b: $B) {
                *self = (Float3::from(*self) $o b).into();
            }
        }
    };
}
packed_assign!(MulAssign mul_assign Float3, *);
packed_assign!(MulAssign mul_assign f32, *);
packed_assign!(DivAssign div_assign Float3, /);
packed_assign!(DivAssign div_assign f32, /);
packed_assign!(AddAssign add_assign Float3, +);

impl PartialEq for Float3 {
    #[inline(always)]
    fn eq(&self, b: &Float3) -> bool {
        self.x == b.x && self.y == b.y && self.z == b.z
    }
}

macro_rules! cmp {
    ($(#[$m:meta])* $f:ident $o:tt) => {
        $(#[$m])*
        #[inline(always)]
        pub fn $f(self, b: Float3) -> Int3 {
            Int3 { x: lane(self.x $o b.x), y: lane(self.y $o b.y), z: lane(self.z $o b.z), w: lane(self.w $o b.w) }
        }
    };
}

/// Comparisons that give lane masks: -1 where they hold, 0 elsewhere. For `a == float` or `a > float` make the second
/// argument with `make_float3_f`.
impl Float3 {
    cmp!(
        /// `component_wise_equal(a, b)`
        cmpeq ==);
    cmp!(
        /// `a >= b`
        cmpge >=);
    cmp!(
        /// `a < b`
        cmplt <);
    cmp!(
        /// `a > b`
        cmpgt >);
}

impl Dot for Float3 {
    type Output = f32;
    /// `_mm_dp_ps` with the fourth lane masked: `(x + y) + (z + 0)`. The zero only matters for the sign of a zero.
    #[inline(always)]
    fn dot(self, b: Float3) -> f32 {
        (self.x * b.x + self.y * b.y) + (self.z * b.z + 0.0)
    }
}

#[inline(always)]
pub fn dot_xy(a: Float3, b: Float3) -> f32 {
    a.x * b.x + a.y * b.y
}

impl Len for Float3 {
    type Output = f32;
    #[inline(always)]
    fn len(self) -> f32 {
        sqrtf(dot(self, self))
    }
}

impl ReduceMin for Float3 {
    type Output = f32;
    #[inline(always)]
    fn reduce_min(self) -> f32 {
        min(min(self.x, self.y), self.z)
    }
}

impl ReduceMax for Float3 {
    type Output = f32;
    #[inline(always)]
    fn reduce_max(self) -> f32 {
        max(max(self.x, self.y), self.z)
    }
}

impl LenSquared for Float3 {
    type Output = f32;
    #[inline(always)]
    fn len_squared(self) -> f32 {
        dot(self, self)
    }
}

impl Distance for Float3 {
    type Output = f32;
    #[inline(always)]
    fn distance(self, b: Float3) -> f32 {
        len(self - b)
    }
}

impl Cross for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn cross(self, b: Float3) -> Float3 {
        let a = self;
        Float3 {
            x: a.y * b.z - a.z * b.y,
            y: a.z * b.x - a.x * b.z,
            z: a.x * b.y - a.y * b.x,
            w: a.w * b.w - a.w * b.w,
        }
    }
}

impl Normalize for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn normalize(self) -> Float3 {
        self / len(self)
    }
}

impl MinMax for Float3 {
    #[inline(always)]
    fn op_min(self, b: Float3) -> Float3 {
        Float3 { x: min(self.x, b.x), y: min(self.y, b.y), z: min(self.z, b.z), w: min(self.w, b.w) }
    }
    #[inline(always)]
    fn op_max(self, b: Float3) -> Float3 {
        Float3 { x: max(self.x, b.x), y: max(self.y, b.y), z: max(self.z, b.z), w: max(self.w, b.w) }
    }
}

/// All four lanes, as `_mm_*` does.
macro_rules! lanes {
    ($Trait:ident $f:ident $v:ident => $e:expr) => {
        impl $Trait for Float3 {
            type Output = Float3;
            #[inline(always)]
            fn $f(self) -> Float3 {
                let g = |$v: f32| -> f32 { $e };
                Float3 { x: g(self.x), y: g(self.y), z: g(self.z), w: g(self.w) }
            }
        }
    };
}

/// Three lanes and w = 0, as `make_float3(x, y, z)` does.
macro_rules! xyz {
    ($Trait:ident $f:ident $v:ident => $e:expr) => {
        impl $Trait for Float3 {
            type Output = Float3;
            #[inline(always)]
            fn $f(self) -> Float3 {
                let g = |$v: f32| -> f32 { $e };
                make_float3(g(self.x), g(self.y), g(self.z))
            }
        }
    };
}

lanes!(Fabs fabs v => fabsf(v));
lanes!(Sqrt sqrt v => sqrtf(v));
lanes!(Floor floor v => floorf(v));
lanes!(Ceil ceil v => ceilf(v));
xyz!(Saturate saturate v => saturatef(v));
xyz!(Exp exp v => expf(v));
xyz!(Log log v => logf(v));
xyz!(Sin sin v => sinf(v));
xyz!(Cos cos v => cosf(v));
xyz!(Tan tan v => tanf(v));
xyz!(CompatibleSign compatible_sign v => compatible_signf(v));

/// `round(float3)`: to the nearest whole number, even on ties (unlike `roundf`).
#[inline(always)]
pub fn round(a: Float3) -> Float3 {
    Float3 {
        x: a.x.round_ties_even(),
        y: a.y.round_ties_even(),
        z: a.z.round_ties_even(),
        w: a.w.round_ties_even(),
    }
}

#[inline(always)]
fn trunc(a: Float3) -> Float3 {
    Float3 { x: a.x.trunc(), y: a.y.trunc(), z: a.z.trunc(), w: a.w.trunc() }
}

/// `a - trunc(a / b) * b`, not the exact remainder.
impl Fmod<f32> for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn fmod(self, b: f32) -> Float3 {
        self - trunc(self / b) * make_float3_f(b)
    }
}

/// `a - trunc(a / b) * b`, not the exact remainder.
impl Fmod for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn fmod(self, b: Float3) -> Float3 {
        self - trunc(self / b) * b
    }
}

impl Atan2 for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn atan2(self, x: Float3) -> Float3 {
        make_float3(atan2f(self.x, x.x), atan2f(self.y, x.y), atan2f(self.z, x.z))
    }
}

impl Reflect for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn reflect(self, unit_normal: Float3) -> Float3 {
        self - 2.0 * unit_normal * dot(self, unit_normal)
    }
}

impl Refract<f32> for Float3 {
    #[inline(always)]
    fn refract(self, normal: Float3, eta: f32) -> Float3 {
        let incident = self;
        let k = 1.0 - eta * eta * (1.0 - dot(normal, incident) * dot(normal, incident));
        if k < 0.0 {
            return zero_float3();
        }
        eta * incident - (eta * dot(normal, incident) + sqrtf(k)) * normal
    }
}

impl Faceforward for Float3 {
    #[inline(always)]
    fn faceforward(self, incident: Float3, reference: Float3) -> Float3 {
        if dot(reference, incident) < 0.0 { self } else { -self }
    }
}

#[inline(always)]
pub fn safe_sqrt(a: Float3) -> Float3 {
    sqrt(max(a, zero_float3()))
}

impl Project for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn project(self, v_proj: Float3) -> Float3 {
        let len_squared = dot(v_proj, v_proj);
        if len_squared != 0.0 { (dot(self, v_proj) / len_squared) * v_proj } else { zero_float3() }
    }
}

impl NormalizeLen for Float3 {
    type Output = (Float3, f32);
    #[inline(always)]
    fn normalize_len(self) -> (Float3, f32) {
        let t = len(self);
        let x = 1.0 / t;
        (self * x, t)
    }
}

impl SafeNormalize for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn safe_normalize(self) -> Float3 {
        let t = len(self);
        if t != 0.0 { self * (1.0 / t) } else { self }
    }
}

#[inline(always)]
pub fn safe_normalize_fallback(a: Float3, fallback: Float3) -> Float3 {
    let t = len(a);
    if t != 0.0 { a * (1.0 / t) } else { fallback }
}

#[inline(always)]
pub fn safe_normalize_len(a: Float3, t: &mut f32) -> Float3 {
    *t = len(a);
    if *t != 0.0 { a / *t } else { a }
}

impl SafeDivide for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn safe_divide(self, b: Float3) -> Float3 {
        make_float3(safe_divide(self.x, b.x), safe_divide(self.y, b.y), safe_divide(self.z, b.z))
    }
}

/// `safe_divide(float3, float)`
impl SafeDivide<f32> for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn safe_divide(self, b: f32) -> Float3 {
        if b != 0.0 { self / b } else { zero_float3() }
    }
}

impl IsZero for Float3 {
    #[inline(always)]
    fn is_zero(self) -> bool {
        self == make_float3_f(0.0)
    }
}

#[inline(always)]
pub fn any_zero(a: Float3) -> bool {
    a.x == 0.0 || a.y == 0.0 || a.z == 0.0
}

impl ReduceAdd for Float3 {
    type Output = f32;
    #[inline(always)]
    fn reduce_add(self) -> f32 {
        self.x + self.y + self.z
    }
}

impl Average for Float3 {
    type Output = f32;
    #[inline(always)]
    fn average(self) -> f32 {
        reduce_add(self) * (1.0 / 3.0)
    }
}

/// The sign bit of each mask lane decides (`_mm_blendv_ps`).
impl Select<Int3> for Float3 {
    #[inline(always)]
    fn select(mask: Int3, a: Float3, b: Float3) -> Float3 {
        Float3 {
            x: if mask.x < 0 { a.x } else { b.x },
            y: if mask.y < 0 { a.y } else { b.y },
            z: if mask.z < 0 { a.z } else { b.z },
            w: if mask.w < 0 { a.w } else { b.w },
        }
    }
}

impl Select<Int4> for Float3 {
    #[inline(always)]
    fn select(mask: Int4, a: Float3, b: Float3) -> Float3 {
        select(Int3 { x: mask.x, y: mask.y, z: mask.z, w: mask.w }, a, b)
    }
}

/// `power(float3, float)`
impl Power for Float3 {
    #[inline(always)]
    fn power(self, e: f32) -> Float3 {
        make_float3(powf(self.x, e), powf(self.y, e), powf(self.z, e))
    }
}

impl SafePow for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn safe_pow(self, b: Float3) -> Float3 {
        make_float3(safe_powf(self.x, b.x), safe_powf(self.y, b.y), safe_powf(self.z, b.z))
    }
}

#[inline(always)]
pub fn safe_log(v: Float3) -> Float3 {
    select(v.cmpgt(zero_float3()), log(v), zero_float3())
}

#[inline(always)]
pub fn sincos(x: Float3, sine: &mut Float3, cosine: &mut Float3) {
    *sine = sin(x);
    *cosine = cos(x);
}

#[inline(always)]
pub fn component_wise_equal(a: Float3, b: Float3) -> Int3 {
    a.cmpeq(b)
}

impl ComponentIsZero for Float3 {
    type Output = Int3;
    #[inline(always)]
    fn component_is_zero(self) -> Int3 {
        component_wise_equal(self, zero_float3())
    }
}

impl SafeFlooredFmod for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn safe_floored_fmod(self, b: Float3) -> Float3 {
        select(component_is_zero(b), zero_float3(), self - floor(self / b) * b)
    }
}

/// `wrap(value, max, min)` for `Float3` and `Dual3`.
#[inline(always)]
pub fn wrap<T>(value: T, max: T, min: T) -> T
where
    T: Copy + Sub<Output = T> + Add<Output = T> + SafeFlooredFmod<T, Output = T>,
{
    safe_floored_fmod(value - min, max - min) + min
}

impl SafeFmod for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn safe_fmod(self, b: Float3) -> Float3 {
        select(component_is_zero(b), zero_float3(), fmod(self, b))
    }
}

impl IsfiniteSafe for Float3 {
    #[inline(always)]
    fn isfinite_safe(self) -> bool {
        isfinite_safe(self.x) && isfinite_safe(self.y) && isfinite_safe(self.z)
    }
}

impl EnsureFinite for Float3 {
    type Output = Float3;
    #[inline(always)]
    fn ensure_finite(self) -> Float3 {
        Float3 { x: ensure_finite(self.x), y: ensure_finite(self.y), z: ensure_finite(self.z), w: self.w }
    }
}

/* Triangle */

#[inline(always)]
pub fn triangle_area(v1: Float3, v2: Float3, v3: Float3) -> f32 {
    len(cross(v3 - v2, v1 - v2)) * 0.5
}

/* Orthonormal vectors */

#[inline(always)]
#[allow(non_snake_case)]
pub fn make_orthonormals(N: Float3, a: &mut Float3, b: &mut Float3) {
    if N.x != N.y || N.x != N.z {
        *a = make_float3(N.z - N.y, N.x - N.z, N.y - N.x); //(1,1,1)x N
    } else {
        *a = make_float3(N.z - N.y, N.x + N.z, -N.y - N.x); //(-1,1,1)x N
    }

    *a = normalize(*a);
    *b = cross(N, *a);
}

/// Rotation of point around axis and angle
#[inline(always)]
pub fn rotate_around_axis(p: Float3, axis: Float3, angle: f32) -> Float3 {
    let costheta = cosf(angle);
    let sintheta = sinf(angle);

    make_float3(
        ((costheta + (1.0 - costheta) * axis.x * axis.x) * p.x)
            + (((1.0 - costheta) * axis.x * axis.y - axis.z * sintheta) * p.y)
            + (((1.0 - costheta) * axis.x * axis.z + axis.y * sintheta) * p.z),
        (((1.0 - costheta) * axis.x * axis.y + axis.z * sintheta) * p.x)
            + ((costheta + (1.0 - costheta) * axis.y * axis.y) * p.y)
            + (((1.0 - costheta) * axis.y * axis.z - axis.x * sintheta) * p.z),
        (((1.0 - costheta) * axis.x * axis.z - axis.y * sintheta) * p.x)
            + (((1.0 - costheta) * axis.y * axis.z + axis.x * sintheta) * p.y)
            + ((costheta + (1.0 - costheta) * axis.z * axis.z) * p.z),
    )
}

/// Calculate the angle between the two vectors a and b.
/// The usual approach `acos(dot(a, b))` has severe precision issues for small angles,
/// which are avoided by this method.
/// Based on "Mangled Angles" from https://people.eecs.berkeley.edu/~wkahan/Mindless.pdf
#[inline(always)]
pub fn precise_angle(a: Float3, b: Float3) -> f32 {
    2.0 * atan2f(len(a - b), len(a + b))
}

/// Tangent of the angle between vectors a and b.
#[inline(always)]
pub fn tan_angle(a: Float3, b: Float3) -> f32 {
    len(cross(a, b)) / dot(a, b)
}

/* projections */

impl MapToTube for Float3 {
    type Output = Float2;
    #[inline(always)]
    fn map_to_tube(self) -> Float2 {
        let co = self;
        let len = sqrtf(co.x * co.x + co.y * co.y);
        if len > 0.0 {
            let u = (1.0 - (atan2f(co.x / len, co.y / len) / M_PI_F)) * 0.5;
            let v = (co.z + 1.0) * 0.5;
            make_float2(u, v)
        } else {
            make_float2(0.0, 0.0)
        }
    }
}

impl MapToSphere for Float3 {
    type Output = Float2;
    #[inline(always)]
    fn map_to_sphere(self) -> Float2 {
        let co = self;
        let l = dot(co, co);
        if l > 0.0 {
            let u = if co.x == 0.0 && co.y == 0.0 {
                0.0 /* Otherwise domain error. */
            } else {
                0.5 - atan2f(co.x, co.y) * M_1_2PI_F
            };
            let v = 1.0 - safe_acosf(co.z / sqrtf(l)) * M_1_PI_F;
            make_float2(u, v)
        } else {
            make_float2(0.0, 0.0)
        }
    }
}

#[inline(always)]
pub fn copy_v3_v3(r: &mut [f32], val: Float3) {
    r[0] = val.x;
    r[1] = val.y;
    r[2] = val.z;
}

/// The same bits as whole numbers.
#[inline(always)]
pub fn float3_as_uint3(f: Float3) -> Uint3 {
    make_uint3(f.x.to_bits(), f.y.to_bits(), f.z.to_bits())
}

/// The same bits as floats.
#[inline(always)]
pub fn uint3_as_float3(f: Uint3) -> Float3 {
    make_float3(f32::from_bits(f.x), f32::from_bits(f.y), f32::from_bits(f.z))
}
