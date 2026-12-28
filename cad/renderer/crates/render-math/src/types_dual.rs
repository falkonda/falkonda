/* SPDX-FileCopyrightText: 2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_dual.h`: a value together with its derivatives in screen x and y.

use crate::types_float2::{Float2, make_float2};
use crate::types_float3::{Float3, make_float3, make_float3_f};
use crate::types_float4::{Float4, make_float4, make_float4_3};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dual<T> {
    pub val: T,
    pub dx: T,
    pub dy: T,
}

pub type Dual1 = Dual<f32>;
pub type Dual2 = Dual<Float2>;
pub type Dual3 = Dual<Float3>;
pub type Dual4 = Dual<Float4>;

impl<T: Default> Dual<T> {
    #[inline(always)]
    pub fn new(val: T, dx: T, dy: T) -> Self {
        Dual { val, dx, dy }
    }

    /// `dual(val)`: derivatives are zero.
    #[inline(always)]
    pub fn from_val(val: T) -> Self {
        Dual { val, dx: T::default(), dy: T::default() }
    }
}

macro_rules! lanes {
    ($T:ty: $($f:ident)+) => {
        impl Dual<$T> {
            $(
                #[inline(always)]
                pub fn $f(&self) -> Dual1 {
                    Dual { val: self.val.$f, dx: self.dx.$f, dy: self.dy.$f }
                }
            )+
        }
    };
}
lanes!(Float2: x y);
lanes!(Float3: x y z);
lanes!(Float4: x y z w);

/// `is_dual_v`, `dual_base_t` and `dual_scalar_t` of the original.
pub trait DualType: Copy {
    const IS_DUAL: bool;
    type Base;
    type Scalar;
}
macro_rules! dual_type {
    ($($T:ty: $d:literal $B:ty, $S:ty;)+) => {$(
        impl DualType for $T {
            const IS_DUAL: bool = $d;
            type Base = $B;
            type Scalar = $S;
        }
    )+};
}
dual_type! {
    f32: false f32, f32;
    Float3: false Float3, f32;
    Dual1: true f32, Dual1;
    Dual3: true Float3, Dual1;
}

/// `make_float2(dual3)`
impl From<Dual3> for Dual2 {
    #[inline(always)]
    fn from(a: Dual3) -> Self {
        Dual { val: a.val.into(), dx: a.dx.into(), dy: a.dy.into() }
    }
}

/// `make_float2(dual1, dual1)`
#[inline(always)]
pub fn make_float2_d(a: Dual1, b: Dual1) -> Dual2 {
    Dual { val: make_float2(a.val, b.val), dx: make_float2(a.dx, b.dx), dy: make_float2(a.dy, b.dy) }
}

/// `make_float3(dual1, dual1, dual1)`
#[inline(always)]
pub fn make_float3_d(a: Dual1, b: Dual1, c: Dual1) -> Dual3 {
    Dual {
        val: make_float3(a.val, b.val, c.val),
        dx: make_float3(a.dx, b.dx, c.dx),
        dy: make_float3(a.dy, b.dy, c.dy),
    }
}

/// `make_float3(dual1)`: the same in all lanes.
impl From<Dual1> for Dual3 {
    #[inline(always)]
    fn from(a: Dual1) -> Self {
        Dual { val: make_float3_f(a.val), dx: make_float3_f(a.dx), dy: make_float3_f(a.dy) }
    }
}

/// `make_float3(dual2)`: z is 0.
impl From<Dual2> for Dual3 {
    #[inline(always)]
    fn from(a: Dual2) -> Self {
        Dual { val: a.val.into(), dx: a.dx.into(), dy: a.dy.into() }
    }
}

/// `make_float3(dual4)`: drops w.
impl From<Dual4> for Dual3 {
    #[inline(always)]
    fn from(a: Dual4) -> Self {
        Dual { val: a.val.into(), dx: a.dx.into(), dy: a.dy.into() }
    }
}

/// `make_float4(dual1, dual1, dual1, dual1)`
#[inline(always)]
pub fn make_float4_d(a: Dual1, b: Dual1, c: Dual1, d: Dual1) -> Dual4 {
    Dual {
        val: make_float4(a.val, b.val, c.val, d.val),
        dx: make_float4(a.dx, b.dx, c.dx, d.dx),
        dy: make_float4(a.dy, b.dy, c.dy, d.dy),
    }
}

/// `make_float4(dual3)`: w is 1.
impl From<Dual3> for Dual4 {
    #[inline(always)]
    fn from(a: Dual3) -> Self {
        make_homogeneous_d(a)
    }
}

/// `make_homogeneous(dual3)`
#[inline(always)]
pub fn make_homogeneous_d(a: Dual3) -> Dual4 {
    Dual { val: make_float4_3(a.val, 1.0), dx: make_float4_3(a.dx, 0.0), dy: make_float4_3(a.dy, 0.0) }
}
