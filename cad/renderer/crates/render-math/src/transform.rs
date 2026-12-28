/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/transform.h`, `util/transform.cpp` and `util/transform_avx2.cpp`.

#[cfg(target_arch = "nvptx64")]
use crate::no_std::{f32::Real as _, f64::Real as _};
use crate::boundbox::BoundBox2D;
use crate::math_base::{FLT_MAX, M_SQRT2_F, acosf, cosf, fabsf, float_to_int, sinf};
use crate::math_float4::{madd, shuffle1, zero_float4};
use crate::overload::*;
use crate::projection::{ProjectionTransform, projection_to_transform, projection_transpose};
use crate::types_dual::{Dual, Dual1, Dual3, make_float3_d};
use crate::types_float2::{Float2, make_float2};
use crate::types_float3::{Float3, make_float3};
use crate::types_float4::{Float4, PackedFloat4, make_float4, make_float4_3};
use core::ops::{Add, Mul};

/// `to_global(float2, X, Y)`: transform p from a local coordinate system (spanned by X and Y) into global coordinates.
#[inline(always)]
#[allow(non_snake_case)]
pub fn to_global2<T>(p: Float2, X: T, Y: T) -> T
where
    T: Add<Output = T>,
    f32: Mul<T, Output = T>,
{
    p.x * X + p.y * Y
}

/// `to_global(float3, X, Y, Z)`: transform p from a local coordinate system (spanned by X, Y and Z) into global
/// coordinates.
#[inline(always)]
#[allow(non_snake_case)]
pub fn to_global<T>(p: Float3, X: T, Y: T, Z: T) -> T
where
    T: Add<Output = T>,
    f32: Mul<T, Output = T>,
{
    p.x * X + p.y * Y + p.z * Z
}

/// `to_local(p, X, Y)`: transform p from global coordinates into a local coordinate system (spanned by X and Y).
#[inline(always)]
#[allow(non_snake_case)]
pub fn to_local2<T: Dot<Output = f32>>(p: T, X: T, Y: T) -> Float2 {
    make_float2(dot(p, X), dot(p, Y))
}

/// What `to_local`, `transform_point`, `transform_direction` and `transform_direction_transposed` take: `Float3` or
/// `Dual3`.
pub trait Transformable: Copy {
    fn to_local(self, x: Float3, y: Float3, z: Float3) -> Self;
    fn transform_point(self, t: &Transform) -> Self;
    fn transform_direction(self, t: &Transform) -> Self;
}

/// `to_local(p, X, Y, Z)`: transform p from global coordinates into a local coordinate system (spanned by X, Y and Z).
#[inline(always)]
#[allow(non_snake_case)]
pub fn to_local<T: Transformable>(p: T, X: Float3, Y: Float3, Z: Float3) -> T {
    <T as Transformable>::to_local(p, X, Y, Z)
}

/// Affine transformation, stored as 4x3 matrix.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Transform {
    pub x: Float4,
    pub y: Float4,
    pub z: Float4,
}
crate::types_base::impl_index!(Transform, Float4, 0 => x, 1 => y, 2 => z);

/// Transform decomposed in rotation/translation/scale. we use the same data
/// structure as Transform, and tightly pack decomposition into it. first the
/// rotation (4), then translation (3), then 3x3 scale matrix (9).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DecomposedTransform {
    pub x: Float4,
    pub y: Float4,
    pub z: Float4,
    pub w: Float4,
}

/* Functions */

/// The columns of the matrix, the translation last with w = `last`: what `_MM_TRANSPOSE4_PS` gives.
#[inline(always)]
fn columns(t: &Transform, last: f32) -> [Float4; 4] {
    [
        make_float4(t.x.x, t.y.x, t.z.x, 0.0),
        make_float4(t.x.y, t.y.y, t.z.y, 0.0),
        make_float4(t.x.z, t.y.z, t.z.z, 0.0),
        make_float4(t.x.w, t.y.w, t.z.w, last),
    ]
}

/// `float3(float4.m128)`: keeps w.
#[inline(always)]
fn float3_m128(a: Float4) -> Float3 {
    Float3 { x: a.x, y: a.y, z: a.z, w: a.w }
}

/// `float4(float3.m128)`: keeps w.
#[inline(always)]
fn float4_m128(a: Float3) -> Float4 {
    make_float4(a.x, a.y, a.z, a.w)
}

impl Transformable for Float3 {
    #[inline(always)]
    fn to_local(self, x: Float3, y: Float3, z: Float3) -> Float3 {
        make_float3(dot(self, x), dot(self, y), dot(self, z))
    }

    /// Adds from the translation on: `((z*Z + W) + y*Y) + x*X`.
    #[inline(always)]
    fn transform_point(self, t: &Transform) -> Float3 {
        let aa = float4_m128(self);
        let [x, y, z, w] = columns(t, 1.0);
        let mut tmp = w;
        tmp = madd(shuffle1::<2>(aa), z, tmp);
        tmp = madd(shuffle1::<1>(aa), y, tmp);
        tmp = madd(shuffle1::<0>(aa), x, tmp);
        float3_m128(tmp)
    }

    #[inline(always)]
    fn transform_direction(self, t: &Transform) -> Float3 {
        let aa = float4_m128(self);
        let [x, y, z, _] = columns(t, 0.0);
        let mut tmp = shuffle1::<2>(aa) * z;
        tmp = madd(shuffle1::<1>(aa), y, tmp);
        tmp = madd(shuffle1::<0>(aa), x, tmp);
        float3_m128(tmp)
    }
}

impl Transformable for Dual3 {
    #[inline(always)]
    fn to_local(self, x: Float3, y: Float3, z: Float3) -> Dual3 {
        let (a, b, c): (Dual1, Dual1, Dual1) = (dot(self, x), dot(self, y), dot(self, z));
        make_float3_d(a, b, c)
    }

    #[inline(always)]
    fn transform_point(self, t: &Transform) -> Dual3 {
        Dual {
            val: transform_point(t, self.val),
            dx: transform_direction(t, self.dx),
            dy: transform_direction(t, self.dy),
        }
    }

    /// Goes through `to_local`, so it adds in another order than the `Float3` version.
    #[inline(always)]
    fn transform_direction(self, t: &Transform) -> Dual3 {
        to_local(self, t.x.into(), t.y.into(), t.z.into())
    }
}

#[inline(always)]
pub fn transform_point<T: Transformable>(t: &Transform, a: T) -> T {
    a.transform_point(t)
}

#[inline(always)]
pub fn transform_direction<T: Transformable>(t: &Transform, a: T) -> T {
    a.transform_direction(t)
}

#[inline(always)]
pub fn transform_direction_transposed<T: Transformable>(t: &Transform, a: T) -> T {
    let x = make_float3(t.x.x, t.y.x, t.z.x);
    let y = make_float3(t.x.y, t.y.y, t.z.y);
    let z = make_float3(t.x.z, t.y.z, t.z.z);

    to_local(a, x, y, z)
}

/// `make_transform(a .. l)`, row by row.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub const fn make_transform(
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
) -> Transform {
    Transform { x: make_float4(a, b, c, d), y: make_float4(e, f, g, h), z: make_float4(i, j, k, l) }
}

/// `make_transform(float3, float3, float3)`: rows, without translation.
#[inline(always)]
pub const fn make_transform_rows(x: Float3, y: Float3, z: Float3) -> Transform {
    Transform { x: make_float4_3(x, 0.0), y: make_float4_3(y, 0.0), z: make_float4_3(z, 0.0) }
}

#[inline(always)]
pub fn euler_to_transform(euler: Float3) -> Transform {
    let cx = cosf(euler.x);
    let cy = cosf(euler.y);
    let cz = cosf(euler.z);
    let sx = sinf(euler.x);
    let sy = sinf(euler.y);
    let sz = sinf(euler.z);

    let mut t = transform_zero();
    t.x.x = cy * cz;
    t.y.x = cy * sz;
    t.z.x = -sy;

    t.x.y = sy * sx * cz - cx * sz;
    t.y.y = sy * sx * sz + cx * cz;
    t.z.y = cy * sx;

    t.x.z = sy * cx * cz + sx * sz;
    t.y.z = sy * cx * sz - sx * cz;
    t.z.z = cy * cx;

    t
}

/// Constructs a coordinate frame from a normalized normal.
#[inline(always)]
#[allow(non_snake_case)]
pub fn make_transform_frame(N: Float3) -> Transform {
    let dx0 = cross(make_float3(1.0, 0.0, 0.0), N);
    let dx1 = cross(make_float3(0.0, 1.0, 0.0), N);
    let dx = normalize(if dot(dx0, dx0) > dot(dx1, dx1) { dx0 } else { dx1 });
    let dy = normalize(cross(N, dx));
    make_transform(dx.x, dx.y, dx.z, 0.0, dy.x, dy.y, dy.z, 0.0, N.x, N.y, N.z, 0.0)
}

impl Mul for Transform {
    type Output = Transform;
    #[inline(always)]
    fn mul(self, b: Transform) -> Transform {
        let a = self;
        let c_x = make_float4(b.x.x, b.y.x, b.z.x, 0.0);
        let c_y = make_float4(b.x.y, b.y.y, b.z.y, 0.0);
        let c_z = make_float4(b.x.z, b.y.z, b.z.z, 0.0);
        let c_w = make_float4(b.x.w, b.y.w, b.z.w, 1.0);

        let row = |r: Float4| make_float4(dot(r, c_x), dot(r, c_y), dot(r, c_z), dot(r, c_w));
        Transform { x: row(a.x), y: row(a.y), z: row(a.z) }
    }
}

#[inline(always)]
pub const fn transform_zero() -> Transform {
    Transform { x: zero_float4(), y: zero_float4(), z: zero_float4() }
}

/// `transform_translate(float3)`
#[inline(always)]
pub const fn transform_translate(t: Float3) -> Transform {
    make_transform(1.0, 0.0, 0.0, t.x, 0.0, 1.0, 0.0, t.y, 0.0, 0.0, 1.0, t.z)
}

/// `transform_translate(Transform &, float3)`: moves a transform.
#[inline(always)]
pub fn transform_translate_by(tfm: &mut Transform, t: Float3) {
    tfm.x.w += t.x;
    tfm.y.w += t.y;
    tfm.z.w += t.z;
}

/// `transform_scale(float3)`
#[inline(always)]
pub const fn transform_scale(s: Float3) -> Transform {
    make_transform(s.x, 0.0, 0.0, 0.0, 0.0, s.y, 0.0, 0.0, 0.0, 0.0, s.z, 0.0)
}

#[inline(always)]
pub fn transform_rotate(angle: f32, axis: Float3) -> Transform {
    let s = sinf(angle);
    let c = cosf(angle);
    let t = 1.0 - c;

    let axis = normalize(axis);

    make_transform(
        axis.x * axis.x * t + c,
        axis.x * axis.y * t - s * axis.z,
        axis.x * axis.z * t + s * axis.y,
        0.0,
        axis.y * axis.x * t + s * axis.z,
        axis.y * axis.y * t + c,
        axis.y * axis.z * t - s * axis.x,
        0.0,
        axis.z * axis.x * t - s * axis.y,
        axis.z * axis.y * t + s * axis.x,
        axis.z * axis.z * t + c,
        0.0,
    )
}

/// Euler is assumed to be in XYZ order.
#[inline(always)]
pub fn transform_euler(euler: Float3) -> Transform {
    transform_rotate(euler.z, make_float3(0.0, 0.0, 1.0))
        * transform_rotate(euler.y, make_float3(0.0, 1.0, 0.0))
        * transform_rotate(euler.x, make_float3(1.0, 0.0, 0.0))
}

#[inline(always)]
pub const fn transform_identity() -> Transform {
    transform_scale(make_float3(1.0, 1.0, 1.0))
}

#[inline(always)]
fn bits(a: Float4) -> [u32; 4] {
    [a.x.to_bits(), a.y.to_bits(), a.z.to_bits(), a.w.to_bits()]
}

/// Compares bits like the original's memcmp: true for NaN, and 0 is not -0.
impl PartialEq for Transform {
    #[inline(always)]
    fn eq(&self, b: &Transform) -> bool {
        bits(self.x) == bits(b.x) && bits(self.y) == bits(b.y) && bits(self.z) == bits(b.z)
    }
}

#[inline(always)]
pub fn transform_equal_threshold(a: &Transform, b: &Transform, threshold: f32) -> bool {
    for x in 0..3 {
        for y in 0..4 {
            if fabsf(a[x][y] - b[x][y]) > threshold {
                return false;
            }
        }
    }

    true
}

#[inline(always)]
pub fn transform_get_column(t: &Transform, column: usize) -> Float3 {
    make_float3(t.x[column], t.y[column], t.z[column])
}

#[inline(always)]
pub fn transform_set_column(t: &mut Transform, column: usize, value: Float3) {
    t.x[column] = value.x;
    t.y[column] = value.y;
    t.z[column] = value.z;
}

#[inline(always)]
pub fn transform_get_translation(t: &Transform) -> Float3 {
    transform_get_column(t, 3)
}

#[inline(always)]
pub fn transform_uniform_scale(tfm: &Transform, scale: &mut f32) -> bool {
    /* the epsilon here is quite arbitrary, but this function is only used for
     * surface area and bump, where we expect it to not be so sensitive */
    let eps = 1e-6;

    let sx = len_squared(Float3::from(tfm.x));
    let sy = len_squared(Float3::from(tfm.y));
    let sz = len_squared(Float3::from(tfm.z));
    let stx = len_squared(transform_get_column(tfm, 0));
    let sty = len_squared(transform_get_column(tfm, 1));
    let stz = len_squared(transform_get_column(tfm, 2));

    if fabsf(sx - sy) < eps
        && fabsf(sx - sz) < eps
        && fabsf(sx - stx) < eps
        && fabsf(sx - sty) < eps
        && fabsf(sx - stz) < eps
    {
        *scale = sx;
        return true;
    }

    false
}

#[inline(always)]
pub fn transform_negative_scale(tfm: &Transform) -> bool {
    let c0 = transform_get_column(tfm, 0);
    let c1 = transform_get_column(tfm, 1);
    let c2 = transform_get_column(tfm, 2);

    dot(cross(c0, c1), c2) < 0.0
}

#[inline(always)]
pub fn transform_clear_scale(tfm: &Transform) -> Transform {
    let mut ntfm = *tfm;

    let c0 = normalize(transform_get_column(&ntfm, 0));
    transform_set_column(&mut ntfm, 0, c0);
    let c1 = normalize(transform_get_column(&ntfm, 1));
    transform_set_column(&mut ntfm, 1, c1);
    let c2 = normalize(transform_get_column(&ntfm, 2));
    transform_set_column(&mut ntfm, 2, c2);

    ntfm
}

#[inline(always)]
pub const fn transform_empty() -> Transform {
    transform_zero()
}

/* Motion Transform */

#[inline(always)]
pub fn quat_interpolate(q1: Float4, q2: Float4, t: f32) -> Float4 {
    /* NOTE: this does not ensure rotation around shortest angle, q1 and q2
     * are assumed to be matched already in transform_motion_decompose */
    let costheta = dot(q1, q2);

    if costheta > 0.9995 {
        /* linear interpolation in degenerate case */
        return normalize((1.0 - t) * q1 + t * q2);
    }
    /* slerp */
    let theta = acosf(clamp(costheta, -1.0, 1.0));
    let qperp = normalize(q2 - q1 * costheta);
    let thetap = theta * t;
    q1 * cosf(thetap) + qperp * sinf(thetap)
}

/// The cross product with a fused multiplication, as Embree does it on processors with AVX2.
#[inline(always)]
fn transform_inverse_cross_fused(a: Float3, b: Float3) -> Float3 {
    make_float3(
        f32::mul_add(a.y, b.z, -(a.z * b.y)),
        f32::mul_add(a.z, b.x, -(a.x * b.z)),
        f32::mul_add(a.x, b.y, -(a.y * b.x)),
    )
}

#[inline(always)]
fn transform_inverse_with(tfm: Transform, transform_inverse_cross: impl Fn(Float3, Float3) -> Float3) -> Transform {
    /* This implementation matches the one in Embree exactly, to ensure consistent
     * results with the ray intersection of instances. */
    let mut x = make_float3(tfm.x.x, tfm.y.x, tfm.z.x);
    let mut y = make_float3(tfm.x.y, tfm.y.y, tfm.z.y);
    let mut z = make_float3(tfm.x.z, tfm.y.z, tfm.z.z);
    let w = make_float3(tfm.x.w, tfm.y.w, tfm.z.w);

    /* Compute determinant. */
    let mut det = dot(x, transform_inverse_cross(y, z));

    if det == 0.0 {
        /* Matrix is degenerate (e.g. 0 scale on some axis), ideally we should
         * never be in this situation, but try to invert it anyway with tweak.
         *
         * This logic does not match Embree which would just give an invalid
         * matrix. A better solution would be to remove this and ensure any object
         * matrix is valid. */
        x.x += 1e-8;
        y.y += 1e-8;
        z.z += 1e-8;

        /* The plain cross product also in the AVX2 version. */
        det = dot(x, cross(y, z));
        if det == 0.0 {
            det = FLT_MAX;
        }
    }

    /* Divide adjoint matrix by the determinant to compute inverse of 3x3 matrix. */
    let inverse_x = transform_inverse_cross(y, z) / det;
    let inverse_y = transform_inverse_cross(z, x) / det;
    let inverse_z = transform_inverse_cross(x, y) / det;

    /* Compute translation and fill transform. */
    Transform {
        x: make_float4_3(inverse_x, -dot(inverse_x, w)),
        y: make_float4_3(inverse_y, -dot(inverse_y, w)),
        z: make_float4_3(inverse_z, -dot(inverse_z, w)),
    }
}

/// The version for processors without AVX2.
#[inline]
pub fn transform_inverse_impl(tfm: Transform) -> Transform {
    transform_inverse_with(tfm, cross)
}

/// The original takes its AVX2 version (with a fused multiplication) on every processor that has it, also from the
/// plain kernel. Here it is always that one, so that results do not depend on the machine.
#[inline]
pub fn transform_inverse(tfm: Transform) -> Transform {
    transform_inverse_with(tfm, transform_inverse_cross_fused)
}

#[inline(always)]
pub fn transform_compose(tfm: &mut Transform, decomp: &DecomposedTransform) {
    /* rotation */
    let q0 = M_SQRT2_F * decomp.x.w;
    let q1 = M_SQRT2_F * decomp.x.x;
    let q2 = M_SQRT2_F * decomp.x.y;
    let q3 = M_SQRT2_F * decomp.x.z;

    let qda = q0 * q1;
    let qdb = q0 * q2;
    let qdc = q0 * q3;
    let qaa = q1 * q1;
    let qab = q1 * q2;
    let qac = q1 * q3;
    let qbb = q2 * q2;
    let qbc = q2 * q3;
    let qcc = q3 * q3;

    let rotation_x = make_float3(1.0 - qbb - qcc, -qdc + qab, qdb + qac);
    let rotation_y = make_float3(qdc + qab, 1.0 - qaa - qcc, -qda + qbc);
    let rotation_z = make_float3(-qdb + qac, qda + qbc, 1.0 - qaa - qbb);

    /* scale */
    let scale_x = make_float3(decomp.y.w, decomp.z.z, decomp.w.y);
    let scale_y = make_float3(decomp.z.x, decomp.z.w, decomp.w.z);
    let scale_z = make_float3(decomp.z.y, decomp.w.x, decomp.w.w);

    /* compose with translation */
    tfm.x = make_float4(dot(rotation_x, scale_x), dot(rotation_x, scale_y), dot(rotation_x, scale_z), decomp.y.x);
    tfm.y = make_float4(dot(rotation_y, scale_x), dot(rotation_y, scale_y), dot(rotation_y, scale_z), decomp.y.y);
    tfm.z = make_float4(dot(rotation_z, scale_x), dot(rotation_z, scale_y), dot(rotation_z, scale_z), decomp.y.z);
}

/// Interpolate from array of decomposed transforms.
#[inline]
pub fn transform_motion_array_interpolate(
    tfm: &mut Transform,
    motion: &[DecomposedTransform],
    numsteps: i32,
    time: f32,
) {
    /* Figure out which steps we need to interpolate. */
    let maxstep = numsteps - 1;
    let step = min(float_to_int(time * maxstep as f32), maxstep - 1);
    let t = time * maxstep as f32 - step as f32;

    let a = &motion[step as usize];
    let b = &motion[step as usize + 1];

    /* Interpolate rotation, translation and scale. */
    let decomp = DecomposedTransform {
        x: quat_interpolate(a.x, b.x, t),
        y: (1.0 - t) * a.y + t * b.y,
        z: (1.0 - t) * a.z + t * b.z,
        w: (1.0 - t) * a.w + t * b.w,
    };

    /* Compose rotation, translation, scale into matrix. */
    transform_compose(tfm, &decomp);
}

#[inline(always)]
pub fn transform_isfinite_safe(tfm: &Transform) -> bool {
    isfinite_safe(tfm.x) && isfinite_safe(tfm.y) && isfinite_safe(tfm.z)
}

#[inline(always)]
pub fn transform_decomposed_isfinite_safe(decomp: &DecomposedTransform) -> bool {
    isfinite_safe(decomp.x) && isfinite_safe(decomp.y) && isfinite_safe(decomp.z) && isfinite_safe(decomp.w)
}

/// Compares bits like the original's memcmp.
impl PartialEq for DecomposedTransform {
    #[inline(always)]
    fn eq(&self, b: &DecomposedTransform) -> bool {
        bits(self.x) == bits(b.x) && bits(self.y) == bits(b.y) && bits(self.z) == bits(b.z) && bits(self.w) == bits(b.w)
    }
}

/* transform.cpp */

/* Transform Inverse */

pub fn transform_transposed_inverse(tfm: &Transform) -> Transform {
    let iprojection = ProjectionTransform::from(transform_inverse(*tfm));
    projection_to_transform(&projection_transpose(iprojection))
}

/* Motion Transform */

/// NOTE: quaternion (w, x, y, z) is stored as float4(x, y, z, w).
pub fn transform_to_quat(tfm: &Transform) -> Float4 {
    let trace = (tfm[0][0] + tfm[1][1] + tfm[2][2]) as f64;
    let mut qt = zero_float4();

    if trace > 0.0 {
        let mut s = (trace + 1.0).sqrt();

        qt.w = (s / 2.0) as f32;
        s = 0.5 / s;

        qt.x = ((tfm[2][1] - tfm[1][2]) as f64 * s) as f32;
        qt.y = ((tfm[0][2] - tfm[2][0]) as f64 * s) as f32;
        qt.z = ((tfm[1][0] - tfm[0][1]) as f64 * s) as f32;
    } else {
        let mut i = 0;

        if tfm[1][1] > tfm[i][i] {
            i = 1;
        }
        if tfm[2][2] > tfm[i][i] {
            i = 2;
        }

        let j = (i + 1) % 3;
        let k = (j + 1) % 3;

        let mut s = ((tfm[i][i] - (tfm[j][j] + tfm[k][k])) as f64 + 1.0).sqrt();

        let mut q = [0.0f64; 3];
        q[i] = s * 0.5;
        if s != 0.0 {
            s = 0.5 / s;
        }

        let w = (tfm[k][j] - tfm[j][k]) as f64 * s;
        q[j] = (tfm[j][i] + tfm[i][j]) as f64 * s;
        q[k] = (tfm[k][i] + tfm[i][k]) as f64 * s;

        qt.x = q[0] as f32;
        qt.y = q[1] as f32;
        qt.z = q[2] as f32;
        qt.w = w as f32;
    }

    qt
}

#[allow(non_snake_case)]
fn transform_decompose(decomp: &mut DecomposedTransform, tfm: &Transform) {
    /* extract translation */
    decomp.y = make_float4(tfm.x.w, tfm.y.w, tfm.z.w, 0.0);

    /* extract rotation */
    let mut M = *tfm;
    M.x.w = 0.0;
    M.y.w = 0.0;
    M.z.w = 0.0;

    let mut colx = transform_get_column(&M, 0);
    let mut coly = transform_get_column(&M, 1);
    let mut colz = transform_get_column(&M, 2);

    /* extract scale and shear first */
    let mut scale = make_float3(0.0, 0.0, 0.0);
    let mut shear = make_float3(0.0, 0.0, 0.0);
    scale.x = len(colx);
    colx = safe_divide(colx, scale.x);
    shear.z = dot(colx, coly);
    coly -= shear.z * colx;
    scale.y = len(coly);
    coly = safe_divide(coly, scale.y);
    shear.y = dot(colx, colz);
    colz -= shear.y * colx;
    shear.x = dot(coly, colz);
    colz -= shear.x * coly;
    scale.z = len(colz);
    colz = safe_divide(colz, scale.z);

    transform_set_column(&mut M, 0, colx);
    transform_set_column(&mut M, 1, coly);
    transform_set_column(&mut M, 2, colz);

    if transform_negative_scale(&M) {
        scale *= -1.0;
        M = M * transform_scale(make_float3(-1.0, -1.0, -1.0));
    }

    decomp.x = transform_to_quat(&M);

    decomp.y.w = scale.x;
    decomp.z = make_float4(shear.z, shear.y, 0.0, scale.y);
    decomp.w = make_float4(shear.x, 0.0, 0.0, scale.z);
}

/// One decomposed transform for each transform in `motion`.
pub fn transform_motion_decompose(decomp: &mut [DecomposedTransform], motion: &[Transform]) {
    let size = motion.len();

    /* Decompose and correct rotation. */
    for i in 0..size {
        transform_decompose(&mut decomp[i], &motion[i]);

        if i > 0 {
            /* Ensure rotation around shortest angle, negated quaternions are the same
             * but this means we don't have to do the check in quat_interpolate */
            if dot(decomp[i - 1].x, decomp[i].x) < 0.0 {
                decomp[i].x = -decomp[i].x;
            }
        }
    }

    /* Copy rotation to decomposed transform where scale is degenerate. This avoids weird object
     * rotation interpolation when the scale goes to 0 for a time step.
     *
     * Note that this is very simple and naive implementation, which only deals with degenerated
     * scale happening only on one frame. It is possible to improve it further by interpolating
     * rotation into s degenerated range using rotation from time-steps from adjacent non-degenerated
     * time steps. */
    for i in 0..size {
        let scale = make_float3(decomp[i].y.w, decomp[i].z.w, decomp[i].w.w);
        if !is_zero(scale) {
            continue;
        }

        if i > 0 {
            decomp[i].x = decomp[i - 1].x;
        } else if i < size - 1 {
            decomp[i].x = decomp[i + 1].x;
        }
    }
}

pub fn transform_from_viewplane(viewplane: &BoundBox2D) -> Transform {
    transform_scale(make_float3(
        1.0 / (viewplane.right - viewplane.left),
        1.0 / (viewplane.top - viewplane.bottom),
        1.0,
    )) * transform_translate(make_float3(-viewplane.left, -viewplane.bottom, 0.0))
}

/// Transform type with no alignment requirements, for storage only.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PackedTransform {
    pub x: PackedFloat4,
    pub y: PackedFloat4,
    pub z: PackedFloat4,
}

impl From<Transform> for PackedTransform {
    #[inline(always)]
    fn from(a: Transform) -> Self {
        PackedTransform { x: a.x.into(), y: a.y.into(), z: a.z.into() }
    }
}

/// `make_transform(PackedTransform)`
impl From<PackedTransform> for Transform {
    #[inline(always)]
    fn from(a: PackedTransform) -> Self {
        Transform { x: a.x.into(), y: a.y.into(), z: a.z.into() }
    }
}
