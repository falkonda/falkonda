/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/shader_data.h`.
//!
//! Functions to initialize ShaderData given. Could be from an incoming ray, intersection or sampled position.

use render_math::*;

use crate::geom::motion_triangle_shader::motion_triangle_shader_setup;
use crate::geom::object::*;
use crate::geom::triangle::*;
use crate::geom::triangle_intersect::triangle_shader_setup;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::RNGState;
use crate::integrator::state_util::IntegratorGenericState;
use crate::kernel_data_fetch;
use crate::sample::pattern::path_rng_1D;
use crate::types::*;
use crate::util::differential::*;

/// ShaderData setup from incoming ray
#[inline(always)]
pub fn shader_setup_object_transforms(kg: &KernelGlobals, sd: &mut ShaderData, time: f32) {
    if (sd.object_flag & SD_OBJECT_MOTION) != 0 {
        sd.ob_tfm_motion = object_fetch_transform_motion(kg, sd.object, time);
        sd.ob_itfm_motion = transform_inverse(sd.ob_tfm_motion);
    }
}

#[inline]
pub fn shader_setup_from_ray(kg: &KernelGlobals, sd: &mut ShaderData, ray: &Ray, isect: &Intersection) {
    /* Read intersection data into shader globals. */
    sd.u = isect.u;
    sd.v = isect.v;
    sd.ray_length = isect.t;
    sd.type_ = isect.type_;
    sd.object = isect.object;
    sd.object_flag = kernel_data_fetch!(kg, object_flag, sd.object);
    sd.prim = isect.prim;
    sd.runtime_flag = 0;
    sd.shader_flag = 0;

    /* Read matrices and time. */
    sd.time = ray.time;

    shader_setup_object_transforms(kg, sd, ray.time);

    /* Read ray data into shader globals. */
    sd.wi = -ray.D;

    if sd.type_ == PRIMITIVE_TRIANGLE {
        /* static triangle */
        triangle_shader_setup(kg, sd);
    } else {
        debug_assert!(sd.type_ == PRIMITIVE_MOTION_TRIANGLE);
        /* motion triangle */
        motion_triangle_shader_setup(kg, sd);
    }

    if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
        /* instance transform */
        let (mut N, mut Ng, mut dPdu, mut dPdv) = (sd.N, sd.Ng, sd.dPdu, sd.dPdv);
        object_normal_transform(kg, sd, &mut N);
        object_normal_transform(kg, sd, &mut Ng);
        object_dir_transform(kg, sd, &mut dPdu);
        object_dir_transform(kg, sd, &mut dPdv);
        (sd.N, sd.Ng, sd.dPdu, sd.dPdv) = (N, Ng, dPdu, dPdv);
    }

    sd.shader_flag = kernel_data_fetch!(kg, shaders, sd.shader & SHADER_MASK).flags;

    /* backfacing test */
    let backfacing = dot(sd.Ng, sd.wi) < 0.0;

    if backfacing {
        sd.runtime_flag |= SR_BACKFACING;
        sd.Ng = -sd.Ng;
        sd.N = -sd.N;
        sd.dPdu = -sd.dPdu;
        sd.dPdv = -sd.dPdv;
    }

    /* differentials */
    sd.dP = differential_transfer_compact(ray.dP, ray.D, ray.dD, sd.ray_length);
    sd.dI = differential_incoming_compact(ray.dD);
    differential_dudv_compact(&mut sd.du, &mut sd.dv, sd.dPdu, sd.dPdv, sd.dP, sd.Ng);
}

/// ShaderData setup from position sampled on mesh
#[inline]
pub fn shader_setup_from_sample(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    P: Float3,
    Ng: Float3,
    I: Float3,
    shader: i32,
    object: i32,
    prim: i32,
    u: f32,
    v: f32,
    t: f32,
    time: f32,
    object_space: bool,
    is_lamp: bool,
) {
    /* vectors */
    sd.P = P;
    sd.N = Ng;
    sd.Ng = Ng;
    sd.wi = I;
    sd.shader = shader;
    if is_lamp {
        sd.type_ = PRIMITIVE_LAMP;
    } else if prim != PRIM_NONE {
        sd.type_ = PRIMITIVE_TRIANGLE;
    } else {
        sd.type_ = PRIMITIVE_NONE;
    }

    /* primitive */
    sd.object = object;
    /* Currently no access to bvh prim index for strand sd->prim. */
    sd.prim = prim;
    sd.u = u;
    sd.v = v;
    sd.time = time;
    sd.ray_length = t;
    sd.runtime_flag = 0;
    sd.shader_flag = kernel_data_fetch!(kg, shaders, sd.shader & SHADER_MASK).flags;
    sd.object_flag = 0;
    if sd.object != OBJECT_NONE {
        sd.object_flag |= kernel_data_fetch!(kg, object_flag, sd.object);

        shader_setup_object_transforms(kg, sd, time);

        /* transform into world space */
        if object_space {
            let (mut P, mut Ng, mut wi) = (sd.P, sd.Ng, sd.wi);
            object_position_transform(kg, sd, &mut P);
            object_normal_transform(kg, sd, &mut Ng);
            object_dir_transform(kg, sd, &mut wi);
            sd.P = P;
            sd.Ng = Ng;
            sd.N = Ng;
            sd.wi = wi;
        }

        if sd.type_ == PRIMITIVE_TRIANGLE {
            /* smooth normal */
            if (sd.shader & SHADER_SMOOTH_NORMAL) != 0 {
                let mut N = triangle_smooth_normal(kg, Ng, sd.object, sd.object_flag as i32, sd.prim, sd.u, sd.v);

                if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
                    object_normal_transform(kg, sd, &mut N);
                }
                sd.N = N;
            }

            /* dPdu/dPdv */
            let (mut dPdu, mut dPdv) = (zero_float3(), zero_float3());
            triangle_dPdudv(kg, sd.object, sd.prim, &mut dPdu, &mut dPdv);

            if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
                object_dir_transform(kg, sd, &mut dPdu);
                object_dir_transform(kg, sd, &mut dPdv);
            }
            sd.dPdu = dPdu;
            sd.dPdv = dPdv;
        } else {
            sd.dPdu = zero_float3();
            sd.dPdv = zero_float3();
        }
    } else {
        sd.dPdu = zero_float3();
        sd.dPdv = zero_float3();
    }

    /* backfacing test */
    if sd.prim != PRIM_NONE {
        let backfacing = dot(sd.Ng, sd.wi) < 0.0;

        if backfacing {
            sd.runtime_flag |= SR_BACKFACING;
            sd.Ng = -sd.Ng;
            sd.N = -sd.N;
            sd.dPdu = -sd.dPdu;
            sd.dPdv = -sd.dPdv;
        }
    }

    /* no ray differentials here yet */
    sd.dP = differential_zero_compact();
    sd.dI = differential_zero_compact();
    sd.du = differential_zero();
    sd.dv = differential_zero();
}

/// ShaderData setup for displacement
pub fn shader_setup_from_displace(kg: &KernelGlobals, sd: &mut ShaderData, object: i32, prim: i32, u: f32, v: f32) {
    let mut P = zero_float3();
    let mut Ng = zero_float3();
    let I = zero_float3();
    let mut shader = 0;

    triangle_point_normal(kg, object, prim, u, v, &mut P, &mut Ng, &mut shader);

    /* force smooth shading for displacement */
    shader |= SHADER_SMOOTH_NORMAL;

    shader_setup_from_sample(
        kg,
        sd,
        P,
        Ng,
        I,
        shader,
        object,
        prim,
        u,
        v,
        0.0,
        0.5,
        (kernel_data_fetch!(kg, object_flag, object) & SD_OBJECT_TRANSFORM_APPLIED) == 0,
        false,
    );

    /* Assign some incoming direction to avoid division by zero. */
    sd.wi = sd.N;

    /* Set ray differentials based on triangle size for texture filtering.
     * The parametric step across the triangle is 1.0, giving dPdx = dPdu
     * and dPdy = dPdv. */
    sd.du.dx = 1.0;
    sd.du.dy = 0.0;
    sd.dv.dx = 0.0;
    sd.dv.dy = 1.0;
    sd.dP = 0.5 * (len(sd.dPdu) + len(sd.dPdv));
}

/// ShaderData setup from ray into background
#[inline]
pub fn shader_setup_from_background(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    ray_P: Float3,
    ray_D: Float3,
    ray_dD: f32,
    ray_time: f32,
) {
    /* for NDC coordinates */
    sd.ray_P = ray_P;

    /* vectors */
    sd.P = ray_D;
    sd.N = -ray_D;
    sd.Ng = -ray_D;
    sd.wi = -ray_D;
    sd.shader = kg.data.background.surface_shader;
    sd.runtime_flag = 0;
    sd.shader_flag = kernel_data_fetch!(kg, shaders, sd.shader & SHADER_MASK).flags;
    sd.object_flag = 0;
    sd.time = ray_time;
    sd.ray_length = FLT_MAX;

    sd.object = OBJECT_NONE;
    sd.prim = PRIM_NONE;
    sd.type_ = PRIMITIVE_NONE;
    sd.u = 0.0;
    sd.v = 0.0;

    /* dPdu/dPdv */
    /* Construct arbitrary local coordinate system. */
    make_orthonormals(sd.Ng, &mut sd.dPdu, &mut sd.dPdv);

    /* differentials */
    sd.dP = ray_dD;
    sd.dI = differential_incoming_compact(ray_dD);
    /* Make the uv coordinate system match the constructed local coordinate system. */
    sd.dv.dy = sd.dP;
    sd.du.dx = sd.dP;
    sd.dv.dx = 0.0;
    sd.du.dy = 0.0;
}

/// ShaderData setup from point inside volume
#[inline]
pub fn shader_setup_from_volume(sd: &mut ShaderData, ray: &Ray, object: i32) {
    /* vectors */
    sd.P = ray.P + ray.D * ray.tmin;
    sd.N = -ray.D;
    sd.Ng = -ray.D;
    sd.wi = -ray.D;
    sd.shader = SHADER_NONE;
    sd.runtime_flag = 0;
    sd.shader_flag = 0;
    sd.object_flag = 0;
    sd.time = ray.time;
    sd.ray_length = 0.0;

    sd.object = object;
    sd.prim = PRIM_NONE;
    sd.type_ = PRIMITIVE_VOLUME;

    sd.u = 0.0;
    sd.v = 0.0;

    /* dPdu/dPdv */
    sd.dPdu = zero_float3();
    sd.dPdv = zero_float3();

    /* differentials */
    sd.dP = differential_zero_compact();
    sd.dI = differential_zero_compact();
    sd.du = differential_zero();
    sd.dv = differential_zero();

    /* for NDC coordinates */
    sd.ray_P = ray.P;
}

/// If shader requires, draw a random number for sampling a wavelength.
#[inline]
pub fn shader_setup_wavelength<State: IntegratorGenericState>(kg: &KernelGlobals, sd: &mut ShaderData, state: &State) {
    if (sd.shader_flag & SD_REQUIRES_WAVELENGTH) != 0 {
        let mut rng_state = RNGState::default();
        state.path_state_rng_load(&mut rng_state);
        let pixel = rng_state.rng_pixel;
        let sample = rng_state.sample as u32;
        /* Same random number per path, irrelevant of the bounce. */
        sd.rand_wavelength = path_rng_1D(kg, pixel, sample, PRNG_BOUNCE_NUM + PRNG_WAVELENGTH);
    }
}
