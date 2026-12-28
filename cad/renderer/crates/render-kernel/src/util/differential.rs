/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/util/differential.h`.

use render_math::*;

use crate::types::*;

/* See "Tracing Ray Differentials", Homan Igehy, 1999. */

pub fn differential_transfer(
    surface_dP: &mut differential3,
    ray_dP: differential3,
    ray_D: Float3,
    ray_dD: differential3,
    surface_Ng: Float3,
    ray_t: f32,
) {
    /* ray differential transfer through homogeneous medium, to
     * compute dPdx/dy at a shading point from the incoming ray */

    let tmp = ray_D / dot(ray_D, surface_Ng);
    let tmpx = ray_dP.dx + ray_t * ray_dD.dx;
    let tmpy = ray_dP.dy + ray_t * ray_dD.dy;

    surface_dP.dx = tmpx - dot(tmpx, surface_Ng) * tmp;
    surface_dP.dy = tmpy - dot(tmpy, surface_Ng) * tmp;
}

pub fn differential_incoming(dI: &mut differential3, dD: differential3) {
    /* compute dIdx/dy at a shading point, we just need to negate the
     * differential of the ray direction */

    dI.dx = -dD.dx;
    dI.dy = -dD.dy;
}

pub fn differential_dudv(
    du: &mut differential,
    dv: &mut differential,
    mut dPdu: Float3,
    mut dPdv: Float3,
    mut dP: differential3,
    Ng: Float3,
) {
    /* now we have dPdx/dy from the ray differential transfer, and dPdu/dv
     * from the primitive, we can compute dudx/dy and dvdx/dy. these are
     * mainly used for differentials of arbitrary mesh attributes. */

    /* find most stable axis to project to 2D */
    let xn = fabsf(Ng.x);
    let yn = fabsf(Ng.y);
    let zn = fabsf(Ng.z);

    if zn < xn || zn < yn {
        if yn < xn || yn < zn {
            dPdu.x = dPdu.y;
            dPdv.x = dPdv.y;
            dP.dx.x = dP.dx.y;
            dP.dy.x = dP.dy.y;
        }

        dPdu.y = dPdu.z;
        dPdv.y = dPdv.z;
        dP.dx.y = dP.dx.z;
        dP.dy.y = dP.dy.z;
    }

    /* using Cramer's rule, we solve for dudx and dvdx in a 2x2 linear system,
     * and the same for dudy and dvdy. the denominator is the same for both
     * solutions, so we compute it only once.
     *
     * `dP.dx = dPdu * dudx + dPdv * dvdx;`
     * `dP.dy = dPdu * dudy + dPdv * dvdy;` */

    let mut det = dPdu.x * dPdv.y - dPdv.x * dPdu.y;

    if det != 0.0 {
        det = 1.0 / det;
    }

    du.dx = (dP.dx.x * dPdv.y - dP.dx.y * dPdv.x) * det;
    dv.dx = (dP.dx.y * dPdu.x - dP.dx.x * dPdu.y) * det;

    du.dy = (dP.dy.x * dPdv.y - dP.dy.y * dPdv.x) * det;
    dv.dy = (dP.dy.y * dPdu.x - dP.dy.x * dPdu.y) * det;
}

#[inline(always)]
pub fn differential_zero() -> differential {
    differential { dx: 0.0, dy: 0.0 }
}

#[inline(always)]
pub fn differential3_zero() -> differential3 {
    differential3 { dx: zero_float3(), dy: zero_float3() }
}

/* Compact ray differentials that are just a radius to reduce memory usage and access cost
 * on GPUs, basically cone tracing.
 *
 * See above for more accurate reference implementations of ray differentials. */

#[inline(always)]
pub fn differential_zero_compact() -> f32 {
    0.0
}

/// `differential_make_compact` of a radius, of `differential3`, or of a `Dual3`.
pub trait MakeCompact: Copy {
    fn differential_make_compact(self) -> f32;
}

#[inline(always)]
pub fn differential_make_compact<T: MakeCompact>(dD: T) -> f32 {
    dD.differential_make_compact()
}

impl MakeCompact for f32 {
    #[inline(always)]
    fn differential_make_compact(self) -> f32 {
        self
    }
}

impl MakeCompact for differential3 {
    #[inline(always)]
    fn differential_make_compact(self) -> f32 {
        0.5 * (len(self.dx) + len(self.dy))
    }
}

impl MakeCompact for Dual3 {
    #[inline(always)]
    fn differential_make_compact(self) -> f32 {
        0.5 * (len(self.dx) + len(self.dy))
    }
}

#[inline(always)]
pub fn differential_incoming_compact(dD: f32) -> f32 {
    dD
}

#[inline(always)]
pub fn differential_transfer_compact(ray_dP: f32, _ray_D: Float3, ray_dD: f32, ray_t: f32) -> f32 {
    ray_dP + ray_t * ray_dD
}

#[inline(always)]
pub fn differential_from_compact(D: Float3, dD: f32) -> differential3 {
    let mut dx = zero_float3();
    let mut dy = zero_float3();
    make_orthonormals(D, &mut dx, &mut dy);

    differential3 { dx: dD * dx, dy: dD * dy }
}

pub fn differential_dudv_compact(
    du: &mut differential,
    dv: &mut differential,
    dPdu: Float3,
    dPdv: Float3,
    dP: f32,
    Ng: Float3,
) {
    /* TODO: can we speed this up? */
    differential_dudv(du, dv, dPdu, dPdv, differential_from_compact(Ng, dP), Ng);
}
