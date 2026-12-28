/* SPDX-License-Identifier: Apache-2.0 */

//! What `std` has for numbers and `core` has not: only for the graphics card. Roots and rounding are instructions of the
//! card and exact, the others come from `card_trig` and `libm`, whose last bits can differ from the C library's.

macro_rules! real {
    ($T:ident, core: $($exact:ident)+, others: $($name:ident $function:path,)*; $sincos:path, $pow:ident $atan2:ident $hypot:ident) => {
        pub trait Real: Sized {
            $(fn $exact(self) -> Self;)+
            $(fn $name(self) -> Self;)*
            fn mul_add(self, a: Self, b: Self) -> Self;
            fn powf(self, e: Self) -> Self;
            fn powi(self, e: i32) -> Self;
            fn atan2(self, x: Self) -> Self;
            fn hypot(self, y: Self) -> Self;
            fn sin_cos(self) -> (Self, Self);
        }
        impl Real for $T {
            $(#[inline(always)] fn $exact(self) -> $T { core::$T::math::$exact(self) })+
            $(#[inline(always)] fn $name(self) -> $T { $function(self) })*
            #[inline(always)] fn mul_add(self, a: $T, b: $T) -> $T { core::$T::math::mul_add(self, a, b) }
            #[inline(always)] fn powf(self, e: $T) -> $T { libm::$pow(self, e) }
            #[inline(always)] fn powi(self, e: i32) -> $T { libm::$pow(self, e as $T) }
            #[inline(always)] fn atan2(self, x: $T) -> $T { libm::$atan2(self, x) }
            #[inline(always)] fn hypot(self, y: $T) -> $T { libm::$hypot(self, y) }
            #[inline(always)] fn sin_cos(self) -> ($T, $T) { $sincos(self) }
        }
    };
}

pub mod f32 {
    use crate::card_trig;
    real!(f32, core: sqrt floor ceil trunc round round_ties_even,
        others: tanh libm::tanhf, tan card_trig::tan, sinh libm::sinhf, sin card_trig::sin, log2 libm::log2f,
            log10 libm::log10f, ln libm::logf, ln_1p libm::log1pf, exp libm::expf, exp_m1 libm::expm1f, exp2 libm::exp2f,
            cosh libm::coshf, cos card_trig::cos, cbrt libm::cbrtf, atan libm::atanf, asin card_trig::asin,
            acos libm::acosf,;
        card_trig::sin_cos, powf atan2f hypotf);
}
pub mod f64 {
    real!(f64, core: sqrt floor ceil trunc round round_ties_even, others: ; libm::sincos, pow atan2 hypot);
}
