/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/sun.h`.

use render_math::*;

use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::light::common::*;
use crate::sample::mapping::*;
use crate::types::*;

#[inline(always)]
pub fn sun_light_uv(kg: &KernelGlobals, klight: &KernelLight, D: Float3) -> Float2 {
    /* Map direction (x, y, z) to disk [-0.5, 0.5]^2:
     * r^2 = (1 - z) / (1 - cos(klight->sun.angle))
     * u_ = 0.5 * x * r / sin_angle(D, -klight->co)
     * v_ = 0.5 * y * r / sin_angle(D, -klight->co) */
    let fac = klight.sun().half_inv_sin_half_angle / len(D - Float3::from(klight.co));

    /* Get u axis and v axis. */
    let itfm = lamp_get_inverse_transform(kg, klight);
    let u_ = dot(D, itfm.x.into()) * fac;
    let v_ = dot(D, itfm.y.into()) * fac;

    /* NOTE: Return barycentric coordinates in the same notation as Embree and OptiX. */
    make_float2(v_ + 0.5, -u_ - v_)
}

#[inline(always)]
pub fn sun_light_sample(klight: &KernelLight, rand: Float2, ls: &mut LightSample) -> bool {
    let mut unused = 0.0;
    let Ng = sample_uniform_cone(klight.co.into(), klight.sun().one_minus_cosangle, rand, &mut unused, &mut ls.pdf);
    ls.Ng = Ng.into();

    ls.P = Ng;
    ls.D = -Ng;
    ls.t = FLT_MAX;

    ls.eval_fac = klight.sun().eval_fac;

    true
}

/// Special intersection check.
/// Returns true if the `sun_light_eval_from_intersection()` for this light would return true.
///
/// The intersection parameters t, u, v are optimized for the shadow ray towards a dedicated light:
/// u = v = 0, t = FLT_MAX.
pub fn sun_light_intersect(klight: &KernelLight, ray: &Ray, t: &mut f32) -> bool {
    debug_assert!(klight.type_ == LIGHT_SUN);

    if klight.sun().angle == 0.0 {
        return false;
    }

    if vector_angle(-Float3::from(klight.co), ray.D) > klight.sun().angle {
        return false;
    }

    *t = FLT_MAX;

    true
}

pub fn sun_light_eval_from_intersection(klight: &KernelLight, ray_D: Float3) -> LightEval {
    let sun = klight.sun();
    if sun.angle == 0.0 {
        return LightEval::default();
    }

    if vector_angle(-Float3::from(klight.co), ray_D) > sun.angle {
        return LightEval::default();
    }

    LightEval { eval_fac: sun.eval_fac, pdf: sun.pdf }
}

#[inline(always)]
pub fn sun_light_tree_parameters<const IN_VOLUME_SEGMENT: bool>(
    centroid: Float3,
    theta_e: f32,
    t: f32,
    cos_theta_u: &mut f32,
    distance: &mut Float2,
    point_to_centroid: &mut Float3,
    theta_d: &mut f32,
) -> bool {
    if IN_VOLUME_SEGMENT {
        if t == FLT_MAX {
            /* In world volumes, distant lights can contribute to the lighting of the volume with
             * specific configurations of procedurally generated volumes. Use a ray length of 1.0 in this
             * case to give the distant light some weight, but one that isn't too high for a typical
             * world volume use case. */
            *theta_d = 1.0;
        } else {
            *theta_d = t;
        }
    }

    /* Treating it as a disk light 1 unit away */
    *cos_theta_u = fast_cosf(theta_e);

    *distance = make_float2(1.0 / *cos_theta_u, 1.0);

    *point_to_centroid = -centroid;

    true
}
