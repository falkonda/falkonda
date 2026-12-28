/* SPDX-FileCopyrightText: 2011-2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_quaternion.h`.

use crate::math_base::sqrtf;
use crate::overload::{Dot, MakeZero, dot};
use crate::types_float3::{Float3, make_float3};
use crate::types_float4::{Float4, make_float4};
use crate::types_quaternion::{Quaternion, identity_quaternion, make_quaternion};
use core::ops::*;

impl Neg for Quaternion {
    type Output = Quaternion;
    #[inline(always)]
    fn neg(self) -> Quaternion {
        make_quaternion(-self.w, -self.x, -self.y, -self.z)
    }
}

impl Mul<Quaternion> for f32 {
    type Output = Quaternion;
    #[inline(always)]
    fn mul(self, q: Quaternion) -> Quaternion {
        make_quaternion(self * q.w, self * q.x, self * q.y, self * q.z)
    }
}

impl Mul<f32> for Quaternion {
    type Output = Quaternion;
    #[inline(always)]
    fn mul(self, a: f32) -> Quaternion {
        make_quaternion(self.w * a, self.x * a, self.y * a, self.z * a)
    }
}

impl Add for Quaternion {
    type Output = Quaternion;
    #[inline(always)]
    fn add(self, b: Quaternion) -> Quaternion {
        make_quaternion(self.w + b.w, self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl Sub for Quaternion {
    type Output = Quaternion;
    #[inline(always)]
    fn sub(self, b: Quaternion) -> Quaternion {
        make_quaternion(self.w - b.w, self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl AddAssign for Quaternion {
    #[inline(always)]
    fn add_assign(&mut self, b: Quaternion) {
        *self = *self + b;
    }
}

impl SubAssign for Quaternion {
    #[inline(always)]
    fn sub_assign(&mut self, b: Quaternion) {
        *self = *self - b;
    }
}

impl Dot for Quaternion {
    type Output = f32;
    #[inline(always)]
    fn dot(self, b: Quaternion) -> f32 {
        self.w * b.w + self.x * b.x + self.y * b.y + self.z * b.z
    }
}

#[inline(always)]
pub fn normalized(q: Quaternion) -> Quaternion {
    let len = sqrtf(dot(q, q));
    if len != 0.0 {
        let len_inv = 1.0 / len;
        return make_quaternion(q.w * len_inv, q.x * len_inv, q.y * len_inv, q.z * len_inv);
    }
    identity_quaternion()
}

/// Linear interpolation around the shortest angle.
/// The caller is responsible for ensuring the input quaternions are normalized.
#[inline(always)]
pub fn lerp(q1: Quaternion, q2: Quaternion, t: f32) -> Quaternion {
    /* Ensure rotation around shortest angle, negated quaternions are the same. */
    let q2_shortest_angle = if dot(q1, q2) >= 0.0 { q2 } else { -q2 };
    normalized((1.0 - t) * q1 + t * q2_shortest_angle)
}

impl MakeZero for Quaternion {
    #[inline(always)]
    fn make_zero() -> Quaternion {
        make_quaternion(0.0, 0.0, 0.0, 0.0)
    }
}

/// `make_float3(Quaternion)`: (w, x, y).
impl From<Quaternion> for Float3 {
    #[inline(always)]
    fn from(q: Quaternion) -> Float3 {
        make_float3(q.w, q.x, q.y)
    }
}

/// `make_float4(Quaternion)`: (w, x, y, z).
impl From<Quaternion> for Float4 {
    #[inline(always)]
    fn from(q: Quaternion) -> Float4 {
        make_float4(q.w, q.x, q.y, q.z)
    }
}

#[inline(always)]
pub fn copy_v4_qt(r: &mut [f32], val: Quaternion) {
    r[0] = val.w;
    r[1] = val.x;
    r[2] = val.y;
    r[3] = val.z;
}
