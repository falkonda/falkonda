/* SPDX-FileCopyrightText: 2020-2022 Blender Authors
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Changed: ported to Rust. */

//! Port of `sky_math.h`: minimal math implementation for the sky models. Unlike the types of `render-math` these divide
//! every lane, and three numbers take 12 bytes.

#![allow(non_camel_case_types, clippy::excessive_precision, clippy::approx_constant)]

use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub};

pub const M_PI_F: f32 = 3.1415926535897932;
pub const M_PI_2_F: f32 = 1.5707963267948966;
pub const M_2PI_F: f32 = 6.2831853071795864;
pub const M_1_PI_F: f32 = 0.3183098861837067;
pub const M_1_4PI_F: f32 = 0.0795774715459476;

macro_rules! vector {
    ($name:ident, $make:ident, $($lane:ident)+) => {
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name {
            $(pub $lane: f32),+
        }
        #[inline(always)]
        pub const fn $make($($lane: f32),+) -> $name {
            $name { $($lane),+ }
        }
        impl Mul<f32> for $name {
            type Output = $name;
            #[inline(always)]
            fn mul(self, b: f32) -> $name {
                $name { $($lane: self.$lane * b),+ }
            }
        }
        impl Mul<$name> for f32 {
            type Output = $name;
            #[inline(always)]
            fn mul(self, b: $name) -> $name {
                $name { $($lane: b.$lane * self),+ }
            }
        }
        impl Div<f32> for $name {
            type Output = $name;
            #[inline(always)]
            fn div(self, b: f32) -> $name {
                $name { $($lane: self.$lane / b),+ }
            }
        }
        vector!(@lanes $name, Add add +, $($lane)+);
        vector!(@lanes $name, Sub sub -, $($lane)+);
        vector!(@lanes $name, Mul mul *, $($lane)+);
        vector!(@lanes $name, Div div /, $($lane)+);
        impl Neg for $name {
            type Output = $name;
            #[inline(always)]
            fn neg(self) -> $name {
                $name { $($lane: -self.$lane),+ }
            }
        }
        impl AddAssign for $name {
            #[inline(always)]
            fn add_assign(&mut self, b: $name) {
                *self = *self + b;
            }
        }
        impl MulAssign for $name {
            #[inline(always)]
            fn mul_assign(&mut self, b: $name) {
                *self = *self * b;
            }
        }
    };
    (@lanes $name:ident, $trait:ident $function:ident $op:tt, $($lane:ident)+) => {
        impl $trait for $name {
            type Output = $name;
            #[inline(always)]
            fn $function(self, b: $name) -> $name {
                $name { $($lane: self.$lane $op b.$lane),+ }
            }
        }
    };
}

vector!(float3, make_float3, x y z);
vector!(float4, make_float4, x y z w);

impl float4 {
    #[inline(always)]
    pub fn lanes(self) -> [f32; 4] {
        [self.x, self.y, self.z, self.w]
    }
}

#[inline(always)]
pub fn sqr(a: f32) -> f32 {
    a * a
}

#[inline(always)]
pub fn safe_sqrtf(f: f32) -> f32 {
    f.max(0.0).sqrt()
}

#[inline(always)]
pub fn dot(a: float3, b: float3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

#[inline(always)]
pub fn len_squared(f: float3) -> f32 {
    dot(f, f)
}

#[inline(always)]
pub fn len(f: float3) -> f32 {
    len_squared(f).sqrt()
}

#[inline(always)]
pub fn distance(a: float3, b: float3) -> f32 {
    len(a - b)
}

#[inline(always)]
pub fn reduce_add(f: float3) -> f32 {
    f.x + f.y + f.z
}

#[inline(always)]
pub fn exp4(a: float4) -> float4 {
    make_float4(a.x.exp(), a.y.exp(), a.z.exp(), a.w.exp())
}

#[inline(always)]
pub fn max4(a: float4, b: f32) -> float4 {
    make_float4(a.x.max(b), a.y.max(b), a.z.max(b), a.w.max(b))
}

/// Not `f32::clamp`: NaN stays, and the limits are not checked.
#[inline(always)]
pub fn clamp(x: f32, min: f32, max: f32) -> f32 {
    if x < min {
        return min;
    }
    if x > max {
        return max;
    }
    x
}

#[inline(always)]
pub fn saturate(a: f32) -> f32 {
    clamp(a, 0.0, 1.0)
}

#[inline(always)]
pub fn mix(x: f32, y: f32, a: f32) -> f32 {
    x + a * (y - x)
}

#[inline(always)]
pub fn mix4(x: float4, y: float4, a: f32) -> float4 {
    x + a * (y - x)
}

#[inline(always)]
pub fn sun_direction(sun_cos_theta: f32) -> float3 {
    make_float3(-(1.0 - sun_cos_theta * sun_cos_theta).sqrt(), 0.0, sun_cos_theta)
}

#[inline(always)]
pub fn ray_sphere_intersection(pos: float3, dir: float3, radius: f32) -> f32 {
    let b = dot(pos, dir);
    let c = dot(pos, pos) - radius * radius;
    if c > 0.0 && b > 0.0 {
        return -1.0;
    }
    let d = b * b - c;
    if d < 0.0 {
        return -1.0;
    }
    if d >= b * b {
        return -b + d.sqrt();
    }
    -b - d.sqrt()
}
