/* SPDX-FileCopyrightText: 2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_dual.h`.

use crate::math_base::*;
use crate::math_float3::{one_float3, safe_log, sincos, zero_float3};
use crate::overload::*;
use crate::types_dual::*;
use crate::types_float2::Float2;
use crate::types_float3::Float3;
use crate::types_float4::Float4;
use crate::types_int3::Int3;
use core::ops::*;

impl<T: MakeZero> MakeZero for Dual<T> {
    #[inline(always)]
    fn make_zero() -> Self {
        Dual { val: make_zero(), dx: make_zero(), dy: make_zero() }
    }
}

impl<T: IsZero> IsZero for Dual<T> {
    #[inline(always)]
    fn is_zero(self) -> bool {
        is_zero(self.val)
    }
}

/// `dual1 < float`; only the value counts.
impl PartialOrd<f32> for Dual1 {
    #[inline(always)]
    fn partial_cmp(&self, b: &f32) -> Option<core::cmp::Ordering> {
        self.val.partial_cmp(b)
    }
}
impl PartialEq<f32> for Dual1 {
    #[inline(always)]
    fn eq(&self, b: &f32) -> bool {
        self.val == *b
    }
}

/// Multiplication of dual by scalar.
macro_rules! dual_mul_scalar {
    ($($T:ty, $S:ty;)+) => {$(
        impl Mul<$S> for Dual<$T> {
            type Output = Dual<$T>;
            #[inline(always)]
            fn mul(self, b: $S) -> Self {
                Dual { val: self.val * b, dx: self.dx * b, dy: self.dy * b }
            }
        }
    )+};
}
dual_mul_scalar! { f32, f32; Float2, f32; Float2, Float2; Float3, f32; Float3, Float3; Float4, f32; Float4, Float4; }

/// Multiplication of scalar by dual, and division of dual by scalar (multiplies with `1 / b`).
macro_rules! same_type {
    ($($T:ty)+) => {$(
        impl Mul<Dual<$T>> for $T {
            type Output = Dual<$T>;
            #[inline(always)]
            fn mul(self, b: Dual<$T>) -> Dual<$T> {
                Dual { val: self * b.val, dx: self * b.dx, dy: self * b.dy }
            }
        }
        impl Div<$T> for Dual<$T> {
            type Output = Dual<$T>;
            #[inline(always)]
            fn div(self, b: $T) -> Dual<$T> {
                let inv_b = 1.0f32 / b;
                Dual { val: self.val * inv_b, dx: self.dx * inv_b, dy: self.dy * inv_b }
            }
        }
        impl Add for Dual<$T> {
            type Output = Dual<$T>;
            #[inline(always)]
            fn add(self, b: Self) -> Self {
                Dual { val: self.val + b.val, dx: self.dx + b.dx, dy: self.dy + b.dy }
            }
        }
        impl Sub for Dual<$T> {
            type Output = Dual<$T>;
            #[inline(always)]
            fn sub(self, b: Self) -> Self {
                Dual { val: self.val - b.val, dx: self.dx - b.dx, dy: self.dy - b.dy }
            }
        }
        impl Neg for Dual<$T> {
            type Output = Dual<$T>;
            #[inline(always)]
            fn neg(self) -> Self {
                Dual { val: -self.val, dx: -self.dx, dy: -self.dy }
            }
        }
        impl DualMath for $T {}
    )+};
}
same_type!(f32 Float2 Float3 Float4);

/// Multiplication and division of duals.
/// `(uv)' = uv' + u'v`, `(u/v)' = (u' - v' * u/v) / v`.
macro_rules! dual_dual {
    ($($T1:ty, $T2:ty;)+) => {$(
        impl Mul<Dual<$T2>> for Dual<$T1> {
            type Output = Dual<$T1>;
            #[inline(always)]
            fn mul(self, v: Dual<$T2>) -> Dual<$T1> {
                let u = self;
                Dual {
                    val: u.val * v.val,
                    dx: u.val * v.dx + u.dx * v.val,
                    dy: u.val * v.dy + u.dy * v.val,
                }
            }
        }
        impl Div<Dual<$T2>> for Dual<$T1> {
            type Output = Dual<$T1>;
            #[inline(always)]
            fn div(self, v: Dual<$T2>) -> Dual<$T1> {
                let u = self;
                let inv_v = 1.0f32 / v.val;
                /* NOTE: Numerically `u/v != u*inv_v`, for compatibility we compute `u/v`. */
                let u_v = u.val / v.val;
                Dual { val: u_v, dx: (u.dx - u_v * v.dx) * inv_v, dy: (u.dy - u_v * v.dy) * inv_v }
            }
        }
        impl DivAssign<Dual<$T2>> for Dual<$T1> {
            #[inline(always)]
            fn div_assign(&mut self, b: Dual<$T2>) {
                *self = *self / b;
            }
        }
    )+};
}
dual_dual! { f32, f32; Float2, f32; Float2, Float2; Float3, f32; Float3, Float3; Float4, f32; Float4, Float4; }

/// Dual plus or minus scalar.
macro_rules! dual_add_scalar {
    ($($T:ty, $S:ty;)+) => {$(
        impl Add<$S> for Dual<$T> {
            type Output = Dual<$T>;
            #[inline(always)]
            fn add(self, b: $S) -> Self {
                Dual { val: self.val + b, dx: self.dx, dy: self.dy }
            }
        }
        impl Sub<$S> for Dual<$T> {
            type Output = Dual<$T>;
            #[inline(always)]
            fn sub(self, b: $S) -> Self {
                Dual { val: self.val - b, dx: self.dx, dy: self.dy }
            }
        }
    )+};
}
dual_add_scalar! { f32, f32; Float2, f32; Float2, Float2; Float3, f32; Float3, Float3; Float4, f32; Float4, Float4; }

/// Scalar plus or minus dual.
macro_rules! scalar_add_dual {
    ($($S:ty, $T:ty;)+) => {$(
        impl Add<Dual<$T>> for $S {
            type Output = Dual<$T>;
            #[inline(always)]
            fn add(self, b: Dual<$T>) -> Dual<$T> {
                Dual { val: self + b.val, dx: b.dx, dy: b.dy }
            }
        }
        impl Sub<Dual<$T>> for $S {
            type Output = Dual<$T>;
            #[inline(always)]
            fn sub(self, b: Dual<$T>) -> Dual<$T> {
                Dual { val: self - b.val, dx: -b.dx, dy: -b.dy }
            }
        }
    )+};
}
scalar_add_dual! { f32, f32; Float2, Float2; f32, Float3; Float3, Float3; Float4, Float4; }

/// What a type must be able to do to be the value of a `Dual`.
pub trait DualMath: Copy + Default + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> {}

/// `chain_rule(u, f, dfdu)`: `dfdx = dfdu * dudx`.
#[inline(always)]
pub fn chain_rule<T: DualMath>(u: Dual<T>, f: T, dfdu: T) -> Dual<T> {
    Dual { val: f, dx: dfdu * u.dx, dy: dfdu * u.dy }
}

/// `chain_rule(u, v, f, dfdu, dfdv)`: `dfdx = dfdu * dudx + dfdv * dvdx`.
#[inline(always)]
pub fn chain_rule2<T: DualMath>(u: Dual<T>, v: Dual<T>, f: T, dfdu: T, dfdv: T) -> Dual<T> {
    Dual { val: f, dx: dfdu * u.dx + dfdv * v.dx, dy: dfdu * u.dy + dfdv * v.dy }
}

impl<M: Copy> Select<M> for Dual3
where
    Float3: Select<M>,
{
    #[inline(always)]
    fn select(mask: M, a: Dual3, b: Dual3) -> Dual3 {
        Dual { val: select(mask, a.val, b.val), dx: select(mask, a.dx, b.dx), dy: select(mask, a.dy, b.dy) }
    }
}

/* Functions with zero derivatives. */

macro_rules! zero_derivative {
    ($($Trait:ident $f:ident;)+) => {$(
        impl<T: $Trait<Output = T> + Default> $Trait for Dual<T> {
            type Output = Dual<T>;
            #[inline(always)]
            fn $f(self) -> Dual<T> {
                Dual::from_val($f(self.val))
            }
        }
    )+};
}
zero_derivative! { Floor floor; Ceil ceil; CompatibleSign compatible_sign; }

/// `f = u - round(u / v) * v, f' = u'.`
impl SafeFmod for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn safe_fmod(self, v: Dual3) -> Dual3 {
        Dual { val: safe_fmod(self.val, v.val), dx: self.dx, dy: self.dy }
    }
}

impl SafeFlooredFmod for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn safe_floored_fmod(self, b: Dual3) -> Dual3 {
        select(component_is_zero(b.val), make_zero(), self - floor(self.val / b.val) * b)
    }
}

/// `safe_divide(dual3, float3)`
impl SafeDivide<Float3> for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn safe_divide(self, g: Float3) -> Dual3 {
        select(component_is_zero(g), make_zero(), self / g)
    }
}

impl SafeDivide for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn safe_divide(self, g: Dual3) -> Dual3 {
        select(component_is_zero(g.val), make_zero(), self / g)
    }
}

impl MinMax for Dual3 {
    #[inline(always)]
    fn op_min(self, b: Dual3) -> Dual3 {
        select(self.val.cmplt(b.val), self, b)
    }
    #[inline(always)]
    fn op_max(self, b: Dual3) -> Dual3 {
        select(self.val.cmpgt(b.val), self, b)
    }
}

/// The original has only `max` for dual1; `min` is its mirror image.
impl MinMax for Dual1 {
    #[inline(always)]
    fn op_min(self, b: Dual1) -> Dual1 {
        if self.val < b.val { self } else { b }
    }
    #[inline(always)]
    fn op_max(self, b: Dual1) -> Dual1 {
        if self.val > b.val { self } else { b }
    }
}

impl Fabs for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn fabs(self) -> Dual3 {
        let mask: Int3 = self.val.cmpgt(zero_float3());
        select(mask, self, -self)
    }
}

impl<T: Average<Output = f32>> Average for Dual<T> {
    type Output = Dual1;
    #[inline(always)]
    fn average(self) -> Dual1 {
        Dual { val: average(self.val), dx: average(self.dx), dy: average(self.dy) }
    }
}

impl<T: ReduceAdd<Output = f32>> ReduceAdd for Dual<T> {
    type Output = Dual1;
    #[inline(always)]
    fn reduce_add(self) -> Dual1 {
        Dual { val: reduce_add(self.val), dx: reduce_add(self.dx), dy: reduce_add(self.dy) }
    }
}

/// `f(u) = sqrt(u), dfdu = 1 / (2 * sqrt(u)).`
impl Sqrt for Dual1 {
    type Output = Dual1;
    #[inline(always)]
    fn sqrt(self) -> Dual1 {
        let f = sqrtf(self.val);
        chain_rule(self, f, 0.5 / f)
    }
}

impl<T: Copy> Len for Dual<T>
where
    Dual<T>: Dot<Output = Dual1>,
{
    type Output = Dual1;
    #[inline(always)]
    fn len(self) -> Dual1 {
        sqrt(dot(self, self))
    }
}

/// `dot(dual<T1>, T2)`: adds `(x + y) + z`, for float3 and dual3 alike.
impl<T: Copy, B> Dot<B> for Dual<T>
where
    Dual<T>: Mul<B, Output = Dual<T>> + ReduceAdd<Output = Dual1>,
{
    type Output = Dual1;
    #[inline(always)]
    fn dot(self, b: B) -> Dual1 {
        reduce_add(self * b)
    }
}

impl<T: Copy> LenSquared for Dual<T>
where
    Dual<T>: Dot<Output = Dual1>,
{
    type Output = Dual1;
    #[inline(always)]
    fn len_squared(self) -> Dual1 {
        dot(self, self)
    }
}

impl<T: Copy> Distance for Dual<T>
where
    Dual<T>: Len<Output = Dual1> + Sub<Output = Dual<T>>,
{
    type Output = Dual1;
    #[inline(always)]
    fn distance(self, b: Dual<T>) -> Dual1 {
        len(self - b)
    }
}

impl Cross for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn cross(self, b: Dual3) -> Dual3 {
        let a = self;
        Dual {
            val: cross(a.val, b.val),
            dx: cross(a.val, b.dx) + cross(a.dx, b.val),
            dy: cross(a.val, b.dy) + cross(a.dy, b.val),
        }
    }
}

/// `cross(dual3, float3)`
impl Cross<Float3> for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn cross(self, b: Float3) -> Dual3 {
        Dual { val: cross(self.val, b), dx: cross(self.dx, b), dy: cross(self.dy, b) }
    }
}

/// `cross(float3, dual3)`
impl Cross<Dual3> for Float3 {
    type Output = Dual3;
    #[inline(always)]
    fn cross(self, b: Dual3) -> Dual3 {
        -cross(b, self)
    }
}

/// `f(u) = 1 / sqrt(u), dfdu = -1 / (2 * u^(3/2)).`
#[inline(always)]
pub fn inversesqrt(u: Dual1) -> Dual1 {
    let f = inversesqrtf(u.val);
    chain_rule(u, f, -0.5 * safe_divide(f, u.val))
}

impl<T: Copy> Normalize for Dual<T>
where
    Dual<T>: LenSquared<Output = Dual1> + Mul<Dual1, Output = Dual<T>>,
{
    type Output = Dual<T>;
    #[inline(always)]
    fn normalize(self) -> Dual<T> {
        self * inversesqrt(len_squared(self))
    }
}

impl<T: MakeZero> SafeNormalize for Dual<T>
where
    Dual<T>: LenSquared<Output = Dual1> + Mul<Dual1, Output = Dual<T>>,
{
    type Output = Dual<T>;
    #[inline(always)]
    fn safe_normalize(self) -> Dual<T> {
        let len_sq = len_squared(self);
        if is_zero(len_sq) { make_zero() } else { self * inversesqrt(len_sq) }
    }
}

/// `f(y, x) = atan2(y, x),
/// dfdx = -y / (x^2 + y^2),
/// dfdy = x / (x^2 + y^2)`
impl Atan2 for Dual1 {
    type Output = Dual1;
    #[inline(always)]
    fn atan2(self, x: Dual1) -> Dual1 {
        let y = self;
        let inv_len = safe_divide(1.0, sqr(x.val) + sqr(y.val));
        let dfdx = -y.val * inv_len;
        let dfdy = x.val * inv_len;
        chain_rule2(x, y, atan2f(y.val, x.val), dfdx, dfdy)
    }
}

/// `f(u) = acos(u), dfdu = -1 / sqrt(1 - u^2).`
impl Acos for Dual1 {
    type Output = Dual1;
    #[inline(always)]
    fn acos(self) -> Dual1 {
        chain_rule(self, acosf(self.val), -inversesqrtf(1.0 - sqr(self.val)))
    }
}

impl SafeAcos for Dual1 {
    type Output = Dual1;
    #[inline(always)]
    fn safe_acos(self) -> Dual1 {
        let u = self;
        let dfdu = if fabsf(u.val) >= 1.0 { 0.0 } else { -inversesqrtf(1.0 - sqr(u.val)) };
        chain_rule(u, safe_acosf(u.val), dfdu)
    }
}

/// `reflect(dual3, T)` for a `Float3` or `Dual3` normal.
impl<N: Copy> Reflect<N> for Dual3
where
    Dual3: Dot<N, Output = Dual1>,
    N: Mul<Dual3, Output = Dual3>,
{
    type Output = Dual3;
    #[inline(always)]
    fn reflect(self, unit_normal: N) -> Dual3 {
        self - unit_normal * Dual3::from(dot(self, unit_normal)) * 2.0f32
    }
}

impl Refract<Dual1> for Dual3 {
    #[inline(always)]
    fn refract(self, normal: Dual3, eta: Dual1) -> Dual3 {
        let incident = self;
        let ni = dot(incident, normal);
        let k = 1.0f32 - eta * eta * (1.0f32 - ni * ni);
        if k.val < 0.0 {
            return Dual3::default();
        }
        incident * eta - normal * (eta * ni + sqrt(k))
    }
}

impl Faceforward for Dual3 {
    #[inline(always)]
    fn faceforward(self, incident: Dual3, reference: Dual3) -> Dual3 {
        if dot(reference, incident) < 0.0 { self } else { -self }
    }
}

impl Project for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn project(self, v_proj: Dual3) -> Dual3 {
        let len_squared = dot(v_proj, v_proj);
        if len_squared.val != 0.0 { v_proj * (dot(self, v_proj) / len_squared) } else { Dual3::default() }
    }
}

impl Sin for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn sin(self) -> Dual3 {
        let (mut sinx, mut cosx) = (zero_float3(), zero_float3());
        sincos(self.val, &mut sinx, &mut cosx);
        chain_rule(self, sinx, cosx)
    }
}

impl Cos for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn cos(self) -> Dual3 {
        let (mut sinx, mut cosx) = (zero_float3(), zero_float3());
        sincos(self.val, &mut sinx, &mut cosx);
        chain_rule(self, cosx, -sinx)
    }
}

impl Tan for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn tan(self) -> Dual3 {
        let tanx = tan(self.val);
        let secx = safe_divide(one_float3(), cos(self.val));
        chain_rule(self, tanx, sqr(secx))
    }
}

/// `f(u, v) = u^v, dfdu = v u^(v-1), dfdv = u^v ln(u).`
impl SafePow for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn safe_pow(self, v: Dual3) -> Dual3 {
        let u = self;
        /* u^(v-1). */
        let u_v_minus_1 = safe_pow(u.val, v.val - 1.0);
        /* u^v = u * u^(v-1). */
        /* NOTE: numerically `u^v != u*u^(v-1)`, but the current behavior matches OSL. */
        let f = u.val * u_v_minus_1;
        chain_rule2(u, v, f, v.val * u_v_minus_1, f * safe_log(u.val))
    }
}

/* Projections. */

impl MapToTube for Dual3 {
    type Output = Dual2;
    #[inline(always)]
    fn map_to_tube(self) -> Dual2 {
        let co = self;
        let length = len(Dual2::from(co));
        if length.val > 0.0 {
            let u = (1.0f32 - (atan2(co.x(), co.y()) / M_PI_F)) * 0.5f32;
            let v = (co.z() + 1.0f32) * 0.5f32;
            make_float2_d(u, v)
        } else {
            Dual2::default()
        }
    }
}

impl MapToSphere for Dual3 {
    type Output = Dual2;
    #[inline(always)]
    fn map_to_sphere(self) -> Dual2 {
        let co = self;
        let l = dot(co, co);
        if l.val > 0.0 {
            let u = if co.val.x == 0.0 && co.val.y == 0.0 {
                Dual1::default() /* Otherwise domain error. */
            } else {
                0.5f32 - atan2(co.x(), co.y()) * M_1_2PI_F
            };
            let v = 1.0f32 - safe_acos(co.z() * inversesqrt(l)) * M_1_PI_F;
            make_float2_d(u, v)
        } else {
            Dual2::default()
        }
    }
}

impl Log for Dual3 {
    type Output = Dual3;
    #[inline(always)]
    fn log(self) -> Dual3 {
        Dual { val: log(self.val), dx: self.dx / self.val, dy: self.dy / self.val }
    }
}
