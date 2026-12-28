/* SPDX-License-Identifier: Apache-2.0 */

//! Traits for the original's templates over types: functions that exist with and without derivatives (`Float3` and
//! `Dual3`), attributes of several types, values on the stack of the shader machine.

use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub};

use render_math::*;

/// `template<typename Float3Type>`: `Float3` or `Dual3`.
pub trait Float3Type:
    DualType<Base = Float3, Scalar: ScalarType>
    + Transformable
    + MakeZero
    + Default
    + Neg<Output = Self>
    + Add<Output = Self>
    + Add<Float3, Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Mul<f32, Output = Self>
{
    /// `Float3Type(val)`: derivatives are zero.
    fn from_val(val: Float3) -> Self;
    /// `make_float3(scalar)`: the same in all components.
    fn from_scalar(scalar: Self::Scalar) -> Self;
    fn val(&self) -> Float3;
    /// The derivatives; zero for a plain `Float3`.
    fn dx(&self) -> Float3;
    fn dy(&self) -> Float3;
    /// From value and derivatives; a plain `Float3` drops them.
    fn new(val: Float3, dx: Float3, dy: Float3) -> Self;
}

/// `dual_scalar_t<Float3Type>`: `f32` or `Dual1`.
pub trait ScalarType:
    DualType<Base = f32>
    + MakeZero
    + Default
    + Neg<Output = Self>
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    fn from_val(val: f32) -> Self;
    fn val(&self) -> f32;
    /// The derivatives; zero for a plain `f32`.
    fn dx(&self) -> f32;
    fn dy(&self) -> f32;
}

macro_rules! plain_type {
    ($T:ident) => {
        #[inline(always)]
        fn from_val(val: $T) -> Self {
            val
        }
        #[inline(always)]
        fn val(&self) -> $T {
            *self
        }
    };
}

macro_rules! dual_type {
    ($T:ident) => {
        #[inline(always)]
        fn from_val(val: $T) -> Self {
            Dual::from_val(val)
        }
        #[inline(always)]
        fn val(&self) -> $T {
            self.val
        }
    };
}

impl ScalarType for f32 {
    plain_type!(f32);
    #[inline(always)]
    fn dx(&self) -> f32 {
        0.0
    }
    #[inline(always)]
    fn dy(&self) -> f32 {
        0.0
    }
}

impl ScalarType for Dual1 {
    dual_type!(f32);
    #[inline(always)]
    fn dx(&self) -> f32 {
        self.dx
    }
    #[inline(always)]
    fn dy(&self) -> f32 {
        self.dy
    }
}

impl Float3Type for Float3 {
    plain_type!(Float3);
    #[inline(always)]
    fn from_scalar(scalar: f32) -> Self {
        make_float3_f(scalar)
    }
    #[inline(always)]
    fn dx(&self) -> Float3 {
        zero_float3()
    }
    #[inline(always)]
    fn dy(&self) -> Float3 {
        zero_float3()
    }
    #[inline(always)]
    fn new(val: Float3, _dx: Float3, _dy: Float3) -> Self {
        val
    }
}

impl Float3Type for Dual3 {
    dual_type!(Float3);
    #[inline(always)]
    fn from_scalar(scalar: Dual1) -> Self {
        scalar.into()
    }
    #[inline(always)]
    fn dx(&self) -> Float3 {
        self.dx
    }
    #[inline(always)]
    fn dy(&self) -> Float3 {
        self.dy
    }
    #[inline(always)]
    fn new(val: Float3, dx: Float3, dy: Float3) -> Self {
        Dual { val, dx, dy }
    }
}
