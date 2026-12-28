/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/projection.h`.

use crate::math_base::{atan2f, cosf, safe_acosf, safe_sqrtf, sin_from_cos, sinf, tanf};
use crate::math_float3::zero_float3;
use crate::overload::{dot, len_squared};
use crate::projection_inverse::projection_inverse_impl;
use crate::transform::{Transform, transform_scale};
use crate::types_float2::{Float2, make_float2};
use crate::types_float3::{Float3, make_float3};
use crate::types_float4::{Float4, make_float4};
use core::ops::Mul;

#[inline]
pub fn direction_to_spherical(dir: Float3) -> Float2 {
    let theta = safe_acosf(dir.z);
    let phi = atan2f(dir.y, dir.x);

    make_float2(theta, phi)
}

#[inline]
pub fn spherical_to_direction(theta: f32, phi: f32) -> Float3 {
    make_float3(sinf(theta) * cosf(phi), sinf(theta) * sinf(phi), cosf(theta))
}

#[inline]
pub fn spherical_cos_to_direction(cos_theta: f32, phi: f32) -> Float3 {
    let sin_theta = sin_from_cos(cos_theta);
    make_float3(sin_theta * cosf(phi), sin_theta * sinf(phi), cos_theta)
}

#[inline(always)]
pub fn polar_to_cartesian(r: f32, phi: f32) -> Float2 {
    make_float2(r * cosf(phi), r * sinf(phi))
}

#[inline(always)]
pub fn disk_to_hemisphere(p: Float2) -> Float3 {
    make_float3(p.x, p.y, safe_sqrtf(1.0 - len_squared(p)))
}

/// 4x4 projection matrix, perspective or orthographic.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectionTransform {
    /* rows */
    pub x: Float4,
    pub y: Float4,
    pub z: Float4,
    pub w: Float4,
}

/// `ProjectionTransform(Transform)`
impl From<Transform> for ProjectionTransform {
    #[inline(always)]
    fn from(tfm: Transform) -> Self {
        ProjectionTransform { x: tfm.x, y: tfm.y, z: tfm.z, w: make_float4(0.0, 0.0, 0.0, 1.0) }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PerspectiveMotionTransform {
    pub pre: ProjectionTransform,
    pub post: ProjectionTransform,
}

/* Functions */

#[inline(always)]
pub fn transform_perspective(t: &ProjectionTransform, a: Float3) -> Float3 {
    let b = make_float4(a.x, a.y, a.z, 1.0);
    let c = make_float3(dot(t.x, b), dot(t.y, b), dot(t.z, b));
    let w = dot(t.w, b);

    if w != 0.0 { c / w } else { zero_float3() }
}

#[inline(always)]
pub fn transform_perspective_direction(t: &ProjectionTransform, a: Float3) -> Float3 {
    make_float3(
        a.x * t.x.x + a.y * t.x.y + a.z * t.x.z,
        a.x * t.y.x + a.y * t.y.y + a.z * t.y.z,
        a.x * t.z.x + a.y * t.z.y + a.z * t.z.z,
    )
}

/// Applies transform t to point a with given derivatives `da/dx` and `da/dy`.
/// Returns t(a) and sets `out_dx/dy` to the values of `dt(a)/dx` and `dt(a)/dy`, respectively.
#[inline(always)]
pub fn transform_perspective_deriv(
    t: &ProjectionTransform,
    a: Float3,
    dx: Float3,
    dy: Float3,
    out_dx: &mut Float3,
    out_dy: &mut Float3,
) -> Float3 {
    let b = make_float4(a.x, a.y, a.z, 1.0);
    let c = make_float3(dot(t.x, b), dot(t.y, b), dot(t.z, b));
    let w = dot(t.w, b);

    if w != 0.0 {
        *out_dx = (transform_perspective_direction(t, dx) - dot(Float3::from(t.w), dx) * c) / w;
        *out_dy = (transform_perspective_direction(t, dy) - dot(Float3::from(t.w), dy) * c) / w;
        c / w
    } else {
        *out_dx = zero_float3();
        *out_dy = zero_float3();
        zero_float3()
    }
}

/// `make_projection(a .. p)`, row by row.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub const fn make_projection(
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    g: f32,
    h: f32,
    i: f32,
    j: f32,
    k: f32,
    l: f32,
    m: f32,
    n: f32,
    o: f32,
    p: f32,
) -> ProjectionTransform {
    ProjectionTransform {
        x: make_float4(a, b, c, d),
        y: make_float4(e, f, g, h),
        z: make_float4(i, j, k, l),
        w: make_float4(m, n, o, p),
    }
}

#[inline(always)]
pub const fn projection_identity() -> ProjectionTransform {
    make_projection(1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0)
}

#[inline(always)]
pub fn projection_to_transform(a: &ProjectionTransform) -> Transform {
    Transform { x: a.x, y: a.y, z: a.z }
}

#[inline(always)]
pub fn projection_transpose(a: ProjectionTransform) -> ProjectionTransform {
    ProjectionTransform {
        x: make_float4(a.x.x, a.y.x, a.z.x, a.w.x),
        y: make_float4(a.x.y, a.y.y, a.z.y, a.w.y),
        z: make_float4(a.x.z, a.y.z, a.z.z, a.w.z),
        w: make_float4(a.x.w, a.y.w, a.z.w, a.w.w),
    }
}

/// The identity if there is no inverse.
#[inline]
#[allow(non_snake_case)]
pub fn projection_inverse(tfm: ProjectionTransform) -> ProjectionTransform {
    let rows = |t: ProjectionTransform| [t.x, t.y, t.z, t.w].map(|r| [r.x, r.y, r.z, r.w]);
    let mut M = rows(tfm);
    let mut R = rows(projection_identity());

    if !projection_inverse_impl(&mut R, &mut M) {
        return projection_identity();
    }

    let [x, y, z, w] = R.map(|r| make_float4(r[0], r[1], r[2], r[3]));
    ProjectionTransform { x, y, z, w }
}

impl Mul for ProjectionTransform {
    type Output = ProjectionTransform;
    #[inline(always)]
    fn mul(self, b: ProjectionTransform) -> ProjectionTransform {
        let a = self;
        let c = projection_transpose(b);

        let row = |r: Float4| make_float4(dot(r, c.x), dot(r, c.y), dot(r, c.z), dot(r, c.w));
        ProjectionTransform { x: row(a.x), y: row(a.y), z: row(a.z), w: row(a.w) }
    }
}

impl Mul<Transform> for ProjectionTransform {
    type Output = ProjectionTransform;
    #[inline(always)]
    fn mul(self, b: Transform) -> ProjectionTransform {
        self * ProjectionTransform::from(b)
    }
}

impl Mul<ProjectionTransform> for Transform {
    type Output = ProjectionTransform;
    #[inline(always)]
    fn mul(self, b: ProjectionTransform) -> ProjectionTransform {
        ProjectionTransform::from(self) * b
    }
}

#[inline(always)]
pub fn projection_perspective(fov: f32, n: f32, f: f32) -> ProjectionTransform {
    let persp = make_projection(
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        f / (f - n),
        -f * n / (f - n),
        0.0,
        0.0,
        1.0,
        0.0,
    );

    let inv_angle = 1.0 / tanf(0.5 * fov);

    let scale = transform_scale(make_float3(inv_angle, inv_angle, 1.0));

    scale * persp
}

#[inline(always)]
pub fn projection_orthographic(znear: f32, zfar: f32) -> ProjectionTransform {
    let t = transform_scale(make_float3(1.0, 1.0, 1.0 / (zfar - znear)));

    ProjectionTransform::from(t)
}
