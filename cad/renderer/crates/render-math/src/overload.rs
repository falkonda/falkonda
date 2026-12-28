/* SPDX-License-Identifier: Apache-2.0 */

//! C++ picks a function by the types of its arguments; Rust does it with traits. Every function of `src/util` that
//! exists for several types has one trait here and one free function with the original's name, so that ported code can
//! say `dot(a, b)`, `normalize(v)` or `max(a, b)` as the original does. The files `math_*.rs` hold the implementations.
//! All of it is resolved while compiling.

macro_rules! overload {
    ($($(#[$m:meta])* $Trait:ident $(<$P:ident $(= $D:ty)?>)?: $f:ident($self:ident $(, $a:ident: $t:ty)*) $(-> $R:ty)?;)+) => {$(
        $(#[$m])*
        pub trait $Trait $(<$P $(= $D)?>)?: Copy {
            type Output;
            fn $f($self $(, $a: $t)*) -> Self::Output;
        }
    )+};
}

overload! {
    Dot<B = Self>: dot(self, b: B);
    Cross<B = Self>: cross(self, b: B);
    SafeDivide<B = Self>: safe_divide(self, b: B);
    Fmod<B = Self>: fmod(self, b: B);
    SafeFmod<B = Self>: safe_fmod(self, b: B);
    SafeFlooredFmod<B = Self>: safe_floored_fmod(self, b: B);
    Atan2<B = Self>: atan2(self, x: B);
    SafePow<B = Self>: safe_pow(self, b: B);
    Reflect<B = Self>: reflect(self, unit_normal: B);
    Project<B = Self>: project(self, v_proj: B);
    Distance<B = Self>: distance(self, b: B);
    Len: len(self);
    LenSquared: len_squared(self);
    ReduceAdd: reduce_add(self);
    ReduceMin: reduce_min(self);
    ReduceMax: reduce_max(self);
    Average: average(self);
    Normalize: normalize(self);
    NormalizeLen: normalize_len(self);
    SafeNormalize: safe_normalize(self);
    Fabs: fabs(self);
    Floor: floor(self);
    Ceil: ceil(self);
    Sqrt: sqrt(self);
    Exp: exp(self);
    Log: log(self);
    Sin: sin(self);
    Cos: cos(self);
    Tan: tan(self);
    Acos: acos(self);
    SafeAcos: safe_acos(self);
    Saturate: saturate(self);
    CompatibleSign: compatible_sign(self);
    ComponentIsZero: component_is_zero(self);
    EnsureFinite: ensure_finite(self);
    MapToTube: map_to_tube(self);
    MapToSphere: map_to_sphere(self);
}

macro_rules! free1 {
    ($($Trait:ident $f:ident;)+) => {$(
        #[inline(always)]
        pub fn $f<A: $Trait>(a: A) -> A::Output {
            <A as $Trait>::$f(a)
        }
    )+};
}

macro_rules! free2 {
    ($($Trait:ident $f:ident;)+) => {$(
        #[inline(always)]
        pub fn $f<A: $Trait<B>, B>(a: A, b: B) -> A::Output {
            <A as $Trait<B>>::$f(a, b)
        }
    )+};
}

free1! {
    Len len;
    LenSquared len_squared;
    ReduceAdd reduce_add;
    ReduceMin reduce_min;
    ReduceMax reduce_max;
    Average average;
    Normalize normalize;
    SafeNormalize safe_normalize;
    Fabs fabs;
    Floor floor;
    Ceil ceil;
    Sqrt sqrt;
    Exp exp;
    Log log;
    Sin sin;
    Cos cos;
    Tan tan;
    Acos acos;
    SafeAcos safe_acos;
    Saturate saturate;
    CompatibleSign compatible_sign;
    ComponentIsZero component_is_zero;
    EnsureFinite ensure_finite;
    MapToTube map_to_tube;
    MapToSphere map_to_sphere;
}

free2! {
    Dot dot;
    Cross cross;
    SafeDivide safe_divide;
    Fmod fmod;
    SafeFmod safe_fmod;
    SafeFlooredFmod safe_floored_fmod;
    Atan2 atan2;
    SafePow safe_pow;
    Reflect reflect;
    Project project;
    Distance distance;
}

/// `*t = len(a); return a / *t`. The original writes the length through a pointer; so does this.
#[inline(always)]
pub fn normalize_len<A: NormalizeLen<Output = (A, f32)>>(a: A, t: &mut f32) -> A {
    let (n, l) = <A as NormalizeLen>::normalize_len(a);
    *t = l;
    n
}

/// `min` and `max`: `(a < b) ? a : b` and `(a > b) ? a : b`, so the second argument wins when one is NaN.
pub trait MinMax: Copy {
    fn op_min(self, b: Self) -> Self;
    fn op_max(self, b: Self) -> Self;
}

#[inline(always)]
pub fn min<T: MinMax>(a: T, b: T) -> T {
    a.op_min(b)
}

#[inline(always)]
pub fn max<T: MinMax>(a: T, b: T) -> T {
    a.op_max(b)
}

#[inline(always)]
pub fn min4<T: MinMax>(a: T, b: T, c: T, d: T) -> T {
    min(min(a, b), min(c, d))
}

#[inline(always)]
pub fn max4<T: MinMax>(a: T, b: T, c: T, d: T) -> T {
    max(max(a, b), max(c, d))
}

/// `min(max(a, mn), mx)`
pub trait Clamp<L = Self, H = L>: Copy {
    fn clamp(self, mn: L, mx: H) -> Self;
}

#[inline(always)]
pub fn clamp<T: Clamp<L, H>, L, H>(a: T, mn: L, mx: H) -> T {
    <T as Clamp<L, H>>::clamp(a, mn, mx)
}

impl<T: MinMax> Clamp for T {
    #[inline(always)]
    fn clamp(self, mn: Self, mx: Self) -> Self {
        min(max(self, mn), mx)
    }
}

pub trait IsZero: Copy {
    fn is_zero(self) -> bool;
}

#[inline(always)]
pub fn is_zero<T: IsZero>(a: T) -> bool {
    <T as IsZero>::is_zero(a)
}

pub trait IsfiniteSafe: Copy {
    fn isfinite_safe(self) -> bool;
}

#[inline(always)]
pub fn isfinite_safe<T: IsfiniteSafe>(a: T) -> bool {
    <T as IsfiniteSafe>::isfinite_safe(a)
}

/// `make_zero<T>()`
pub trait MakeZero: Copy {
    fn make_zero() -> Self;
}

#[inline(always)]
pub fn make_zero<T: MakeZero>() -> T {
    T::make_zero()
}

/// `select(mask, a, b)`: `a` where the mask is set, `b` elsewhere. What "set" means depends on the type, see the
/// implementations.
pub trait Select<M>: Copy {
    fn select(mask: M, a: Self, b: Self) -> Self;
}

#[inline(always)]
pub fn select<M, T: Select<M>>(mask: M, a: T, b: T) -> T {
    T::select(mask, a, b)
}

/// `mask(mask, a)`: replaces elements of `a` with zero where the mask isn't set.
#[inline(always)]
pub fn mask<M, T: Select<M> + MakeZero>(mask: M, a: T) -> T {
    select(mask, a, make_zero())
}

/// `a * a`
#[inline(always)]
pub fn sqr<T: Copy + core::ops::Mul<Output = T>>(a: T) -> T {
    a * a
}

/// `isequal(a, b)`
#[inline(always)]
pub fn isequal<T: PartialEq>(a: T, b: T) -> bool {
    a == b
}

/// `a + t * (b - a)`. Changes monotonically with t, but does not give exactly b at t = 1.
#[inline(always)]
pub fn mix<T, S>(a: T, b: T, t: S) -> T
where
    T: Copy + core::ops::Add<Output = T> + core::ops::Sub<Output = T>,
    S: core::ops::Mul<T, Output = T>,
{
    a + t * (b - a)
}

/// `a + t * (b - a)`
#[inline(always)]
pub fn interp<T>(a: T, b: T, t: f32) -> T
where
    T: Copy + core::ops::Add<Output = T> + core::ops::Sub<Output = T>,
    f32: core::ops::Mul<T, Output = T>,
{
    a + t * (b - a)
}

/// `(1 - t) * a + t * b`. Gives exactly b at t = 1.
#[inline(always)]
pub fn endvalue_preserving_mix<T, S>(a: T, b: T, t: S) -> T
where
    T: Copy + core::ops::Add<Output = T>,
    S: Copy + core::ops::Mul<T, Output = T>,
    f32: core::ops::Sub<S, Output = S>,
{
    (1.0f32 - t) * a + t * b
}

/// `power(v, e)`
pub trait Power: Copy {
    fn power(self, e: f32) -> Self;
}

#[inline(always)]
pub fn power<T: Power>(v: T, e: f32) -> T {
    <T as Power>::power(v, e)
}

/// `refract(incident, normal, eta)`
pub trait Refract<E>: Copy {
    fn refract(self, normal: Self, eta: E) -> Self;
}

#[inline(always)]
pub fn refract<T: Refract<E>, E>(incident: T, normal: T, eta: E) -> T {
    <T as Refract<E>>::refract(incident, normal, eta)
}

/// `faceforward(vector, incident, reference)`
pub trait Faceforward: Copy {
    fn faceforward(self, incident: Self, reference: Self) -> Self;
}

#[inline(always)]
pub fn faceforward<T: Faceforward>(vector: T, incident: T, reference: T) -> T {
    <T as Faceforward>::faceforward(vector, incident, reference)
}

impl Sqrt for f32 {
    type Output = f32;
    #[inline(always)]
    fn sqrt(self) -> f32 {
        /* Without `std` the plain name is this very function. */
        #[cfg(target_arch = "nvptx64")]
        return crate::no_std::f32::Real::sqrt(self);
        #[cfg(not(target_arch = "nvptx64"))]
        f32::sqrt(self)
    }
}

impl Fabs for f32 {
    type Output = f32;
    #[inline(always)]
    fn fabs(self) -> f32 {
        self.abs()
    }
}
